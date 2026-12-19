-- Selected mails being forwarded, each as a mail of its own: one row per mail still to go out.
-- Kept here rather than in memory, so a restart or an unreachable mail server loses none.
CREATE TABLE forward_queue (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- No reference: a mail deleted before it went out is reported, not silently dropped.
    message_id INTEGER NOT NULL,
    -- One or more addresses, separated by ", ".
    recipients TEXT NOT NULL,
    added_at   INTEGER NOT NULL,
    tries      INTEGER NOT NULL DEFAULT 0
);
