-- Q1 (#732): optional, private author reason. Existing appeals retain NULL.
ALTER TABLE work_appeals ADD COLUMN author_reason text
    CHECK (author_reason IS NULL OR char_length(author_reason) BETWEEN 1 AND 2000);
