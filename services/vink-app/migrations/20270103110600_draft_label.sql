-- #1106 · Work names: the label an untitled draft shows is stored beside its title.
-- The App derives `label` from the same format and source in the same conditional UPDATE as
-- `title` and `document` (CHOICE-01 A), so search, sort and cursors read one draft version and a
-- list never parses manuscripts. NULL marks a row saved before this column: its label is unknown
-- (never ''); the list shows the untitled name until that draft's next save. '' means the source
-- has no visible text. The label is never a title and never enters a revision or content hash.
ALTER TABLE working_drafts
    ADD COLUMN label text
    CONSTRAINT working_drafts_label_is_canonical CHECK (
        label IS NULL OR (
            label IS NFC NORMALIZED
            AND char_length(label) <= 256
            AND label = btrim(label, U&'\0009\000a\000b\000c\000d \0085\00a0\1680\2000\2001\2002\2003\2004\2005\2006\2007\2008\2009\200a\2028\2029\202f\205f\3000')
            AND label COLLATE "C" !~ U&'[\0001-\001F\007F-\009F\2028\2029]'
        )
    );

COMMENT ON COLUMN working_drafts.label IS
    'Label inferred from format + source while untitled (#1106); written with title/document. NULL = saved before labels, unknown.';

-- Rewrite only the derived key: the author's title, else the stored label, else the untitled name.
-- Matches domain::draft_query::name_key. Titles, documents, versions and timestamps are unchanged.
ALTER TABLE working_drafts ALTER COLUMN desk_title_key SET EXPRESSION AS (
    vink_desk_key(CASE
        WHEN btrim(title, U&'\0009\000a\000b\000c\000d \0085\00a0\1680\2000\2001\2002\2003\2004\2005\2006\2007\2008\2009\200a\2028\2029\202f\205f\3000') <> '' THEN title
        WHEN btrim(coalesce(label, ''), U&'\0009\000a\000b\000c\000d \0085\00a0\1680\2000\2001\2002\2003\2004\2005\2006\2007\2008\2009\200a\2028\2029\202f\205f\3000') <> '' THEN label
        ELSE 'Bản nháp mới'
    END)
);
