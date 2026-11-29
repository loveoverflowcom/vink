-- Only an open Growth generation has a contemporaneous score projection.
ALTER TABLE reputation_board_entries ADD COLUMN rating_micros bigint;
