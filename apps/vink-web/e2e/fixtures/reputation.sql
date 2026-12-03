-- Isolated browser scenario. Seed projected facts and historical coverage; the real worker
-- must build and qualify both open calendars before the browser can see any board.
BEGIN;
CREATE TEMP TABLE rep_people ON COMMIT DROP AS
SELECT n, md5('vink-678-' || n)::uuid AS id,
    CASE WHEN n=4 THEN 'rep-4-tac-gia-co-handle-dai-kiem-thu' ELSE 'rep-' || n END AS handle
FROM generate_series(1,105) n;
INSERT INTO principals(id,display_name)
SELECT id, CASE
    WHEN n=1 THEN 'Bút danh rất dài của người viết về những ngày mưa trên phố'
    WHEN n=4 THEN 'Nguyễn Hoàng Thiên Phương Uyên Nhi Trường Giang'
    ELSE 'Tác giả ' || n
END FROM rep_people;
INSERT INTO principal_bindings(principal_id,authority,subject_id) SELECT id,'fixture',id::text FROM rep_people;
INSERT INTO author_handle_names(handle,principal_id) SELECT handle,id FROM rep_people;
INSERT INTO author_handle_names(handle,principal_id) SELECT 'rep-ten-cu',id FROM rep_people WHERE n=1;
INSERT INTO author_profiles(principal_id,current_handle) SELECT id,handle FROM rep_people;
UPDATE author_profiles
SET bio = 'Viết bằng mực tím về những con đường và những mùa mưa rất dài.

Một đoạn nữa.',
    policies = policies || '{"following_list":"everyone","following_count":"everyone"}'::jsonb
WHERE principal_id = (SELECT id FROM rep_people WHERE n=4);
INSERT INTO author_follows(follower_id,followee_id,active,version,accepted_order,active_since)
SELECT actor.id,recipient.id,true,1,1,now()
FROM rep_people actor CROSS JOIN rep_people recipient
WHERE (actor.n BETWEEN 5 AND 104 AND recipient.n=4) OR (actor.n=4 AND recipient.n=5);
UPDATE author_handle_rollout SET ready=true;
UPDATE reputation_readiness SET ready_at=now()-interval '100 days',
    week_start=(((now() AT TIME ZONE 'Asia/Ho_Chi_Minh')::date - DATE '1970-01-05') / 7),
    month_start=extract(year FROM now() AT TIME ZONE 'Asia/Ho_Chi_Minh')::bigint * 12
        + extract(month FROM now() AT TIME ZONE 'Asia/Ho_Chi_Minh')::bigint - 1;
UPDATE reputation_statistics_state SET history_from=now()-interval '100 days';
-- Formula v1 golden vector: both component counts give an exact score of 5.000.
INSERT INTO reputation_profiles(principal_id,impact,contribution,score_micros,formula_version)
SELECT id,CASE WHEN n=3 THEN 259374246000 ELSE 1 END,
    CASE WHEN n=3 THEN 259374246000 ELSE 0 END,
    CASE WHEN n=3 THEN 5000000000 ELSE 1009539383 END,1
FROM rep_people WHERE n<=104;
INSERT INTO reputation_ledger(calendar,period,component,actor_id,target_id,recipient_id,net)
SELECT cal.name,cal.period,'impact',actor.id,gen_random_uuid(),recipient.id,1
FROM reputation_readiness r CROSS JOIN LATERAL (VALUES ('week',r.week_start),('month',r.month_start)) cal(name,period)
CROSS JOIN rep_people actor CROSS JOIN rep_people recipient
WHERE actor.n BETWEEN 101 AND 103 AND (recipient.n IN (1,2) OR recipient.n BETWEEN 4 AND 99);
INSERT INTO reputation_ledger(calendar,period,component,actor_id,target_id,recipient_id,net)
SELECT 'week',r.week_start,'contribution',actor.id,gen_random_uuid(),recipient.id,1
FROM reputation_readiness r CROSS JOIN rep_people actor CROSS JOIN rep_people recipient
WHERE actor.n BETWEEN 101 AND 103 AND recipient.n IN (3,100);
INSERT INTO reputation_ledger(calendar,period,component,actor_id,target_id,recipient_id,net)
SELECT 'month',r.month_start,'impact',actor.id,gen_random_uuid(),recipient.id,1
FROM reputation_readiness r CROSS JOIN rep_people actor CROSS JOIN rep_people recipient
WHERE actor.n BETWEEN 53 AND 104 AND recipient.n=3;
INSERT INTO reputation_ledger(calendar,period,component,actor_id,target_id,recipient_id,net)
SELECT 'month',r.month_start,'contribution',actor.id,gen_random_uuid(),recipient.id,1
FROM reputation_readiness r CROSS JOIN rep_people actor CROSS JOIN rep_people recipient
WHERE actor.n BETWEEN 101 AND 103 AND recipient.n=100;
-- Three positive actors qualify; two reversals reduce the month net to +0.8.
INSERT INTO reputation_ledger(calendar,period,component,actor_id,target_id,recipient_id,net)
SELECT 'month',r.month_start,reversal.component,actor.id,gen_random_uuid(),recipient.id,-1
FROM reputation_readiness r
CROSS JOIN (VALUES (104,'impact'),(105,'contribution')) reversal(n,component)
JOIN rep_people actor ON actor.n=reversal.n
CROSS JOIN rep_people recipient WHERE recipient.n=100;
COMMIT;
