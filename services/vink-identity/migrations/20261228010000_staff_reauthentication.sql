-- Null denotes an ordinary sign-in (including challenges from before this migration).
-- Retain the binding even after session cleanup; absence must never unbind a proof.
ALTER TABLE email_challenges ADD COLUMN staff_session_id uuid
    CHECK (staff_session_id IS NULL OR purpose = 'staff_sign_in');
