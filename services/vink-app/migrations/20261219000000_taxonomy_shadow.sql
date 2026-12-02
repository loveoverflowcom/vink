-- Publication owns work_publications.public_epoch. The pointer generation additionally
-- distinguishes R1 → R2 → R1 during one continuously public epoch.
-- Only the scratch operator provisions these grants. No HTTP operation grants rights.
-- Revocation deletes the issued capability and its scratch data. Re-enabling gets a new ID.
ALTER TABLE revision_tag_override_changes DROP CONSTRAINT revision_tag_override_changes_authority_check,
    ADD CHECK (authority IN ('operator','taxonomy_fixture'));

CREATE FUNCTION taxonomy_scratch_binding() RETURNS text LANGUAGE sql STABLE AS $$
    SELECT concat_ws('/', d.oid,f.system_identifier,f.timeline_id,f.issued_xid)
    FROM pg_database d CROSS JOIN app_recovery_fence f
    WHERE d.datname=current_database() AND f.state='open'
$$;
CREATE TABLE taxonomy_fixture_grants (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    database_name name NOT NULL DEFAULT current_database(),
    recovery_binding text NOT NULL DEFAULT taxonomy_scratch_binding(),
    work_id uuid NOT NULL,
    revision_id uuid NOT NULL UNIQUE,
    principal_id uuid NOT NULL REFERENCES principals(id),
    enabled boolean NOT NULL DEFAULT true,
    control_id uuid NOT NULL DEFAULT gen_random_uuid(),
    basis text NOT NULL CHECK (basis = 'synthetic-taxonomy-local-v1'),
    FOREIGN KEY (work_id, revision_id) REFERENCES revisions(work_id,id)
);
CREATE FUNCTION taxonomy_grant_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF (NEW.work_id,NEW.revision_id,NEW.principal_id,NEW.database_name,NEW.recovery_binding,NEW.id) IS DISTINCT FROM
       (OLD.work_id,OLD.revision_id,OLD.principal_id,OLD.database_name,OLD.recovery_binding,OLD.id) THEN
        RAISE EXCEPTION 'revoke and reissue the taxonomy grant';
    END IF;
    NEW.control_id := CASE WHEN OLD.enabled <> NEW.enabled THEN gen_random_uuid() ELSE OLD.control_id END;
    RETURN NEW;
END $$;
CREATE TRIGGER taxonomy_grant_change BEFORE UPDATE ON taxonomy_fixture_grants
FOR EACH ROW EXECUTE FUNCTION taxonomy_grant_change();

CREATE TABLE taxonomy_jobs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    grant_id uuid NOT NULL REFERENCES taxonomy_fixture_grants(id) ON DELETE CASCADE,
    revision_id uuid NOT NULL REFERENCES revisions(id),
    epoch bigint NOT NULL,
    pointer_generation bigint NOT NULL,
    control_id uuid NOT NULL,
    generation bigint NOT NULL CHECK (generation > 0),
    catalog_version bigint NOT NULL,
    policy text NOT NULL DEFAULT 'taxonomy-v1',
    policy_digest text NOT NULL DEFAULT '9bcd0d5c951cf4e79ae7201cbfe9756ae27aaaaf0f5b5edd54fd1b3a8fa43ba4' CHECK (policy_digest ~ '^[0-9a-f]{64}$'),
    model text NOT NULL DEFAULT 'loopback-v1',
    provenance text NOT NULL CHECK (provenance IN ('MOCK','MANUAL')),
    scenario text NOT NULL CHECK (scenario IN ('success','manual','empty','unknown','six','timeout','429','late','malformed')),
    manual_ids uuid[] NOT NULL DEFAULT '{}' CHECK (cardinality(manual_ids) <= 10),
    request_id uuid UNIQUE,
    state text NOT NULL DEFAULT 'queued' CHECK (state IN ('queued','running','retry','applied','failed','stale')),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 3),
    available_at timestamptz NOT NULL DEFAULT now(),
    lease_until timestamptz,
    reason text,
    input_bytes integer,
    elapsed_ms bigint,
    result uuid[] CHECK (cardinality(result) <= 5),
    created_at timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz,
    UNIQUE (grant_id,epoch,generation),
    CHECK ((state = 'applied') = (result IS NOT NULL)),
    CHECK ((state = 'running') = (lease_until IS NOT NULL))
);
CREATE INDEX taxonomy_claim ON taxonomy_jobs(available_at,created_at) WHERE state IN ('queued','running','retry');

-- A publish records only this pointer notification. No grant/job FK lookup or worker
-- lock is taken by the publication transaction. Rollback removes the notification with it.
CREATE TABLE taxonomy_publication_events (
    grant_id uuid NOT NULL,
    revision_id uuid NOT NULL,
    work_id uuid NOT NULL,
    epoch bigint NOT NULL,
    pointer_generation bigint NOT NULL,
    control_id uuid NOT NULL,
    catalog_version bigint NOT NULL,
    PRIMARY KEY(grant_id,epoch,pointer_generation)
);
CREATE FUNCTION taxonomy_publication_job() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND (OLD.revision_id,OLD.generation) = (NEW.revision_id,NEW.generation) THEN
        RETURN NEW;
    END IF;
    INSERT INTO taxonomy_publication_events(grant_id,revision_id,work_id,epoch,pointer_generation,control_id,catalog_version)
    SELECT g.id,NEW.revision_id,NEW.work_id,wp.public_epoch,NEW.generation,g.control_id,c.version
      FROM taxonomy_fixture_grants g JOIN work_publications wp USING(work_id) CROSS JOIN tag_catalog c
     WHERE g.revision_id = NEW.revision_id AND g.enabled AND wp.lifecycle='active' AND g.database_name = current_database() AND g.recovery_binding=taxonomy_scratch_binding() ON CONFLICT DO NOTHING;
    RETURN NEW;
END $$;
CREATE TRIGGER taxonomy_publication_job AFTER INSERT OR UPDATE ON publications
    FOR EACH ROW EXECUTE FUNCTION taxonomy_publication_job();
