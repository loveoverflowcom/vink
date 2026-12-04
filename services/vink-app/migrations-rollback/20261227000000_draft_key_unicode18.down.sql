BEGIN;
ALTER TABLE working_drafts ALTER COLUMN desk_title_key SET EXPRESSION AS (
    vink_desk_key_before_unicode18(CASE WHEN btrim(title, U&'\0009\000a\000b\000c\000d \0085\00a0\1680\2000\2001\2002\2003\2004\2005\2006\2007\2008\2009\200a\2028\2029\202f\205f\3000') = ''
        THEN 'Chưa đặt tên' ELSE title END)
);
DROP FUNCTION vink_desk_key(text);
ALTER FUNCTION vink_desk_key_before_unicode18(text) RENAME TO vink_desk_key;
DELETE FROM _sqlx_migrations WHERE version = 20261227000000;
COMMIT;
