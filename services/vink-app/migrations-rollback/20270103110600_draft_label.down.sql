-- Schema backout of 20270103110600_draft_label. Restores the r2 key and drops the label.
-- An App binary older than #1106 also rereads Markdown titles with the r2 first-H1 rule: a draft
-- saved by the new App that is untitled yet contains a later or nested H1 then fails that check
-- until its author saves it again with a leading H1. Revisions are unaffected (always titled).
BEGIN;
ALTER TABLE working_drafts ALTER COLUMN desk_title_key SET EXPRESSION AS (
    vink_desk_key(CASE WHEN btrim(title, U&'\0009\000a\000b\000c\000d \0085\00a0\1680\2000\2001\2002\2003\2004\2005\2006\2007\2008\2009\200a\2028\2029\202f\205f\3000') = ''
        THEN 'Chưa đặt tên' ELSE title END)
);
ALTER TABLE working_drafts DROP COLUMN label;
DELETE FROM _sqlx_migrations WHERE version = 20270103110600;
COMMIT;
