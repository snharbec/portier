-- Mail in Home can be forwarded, as it arrives, to one address of the user's choosing.
-- Empty: nothing is forwarded.
ALTER TABLE users ADD COLUMN forward_home_to TEXT NOT NULL DEFAULT '';
-- When forwarding was turned on (or pointed elsewhere): only mail from then on is forwarded,
-- so that turning it on does not send a whole Home at once.
ALTER TABLE users ADD COLUMN forward_home_since INTEGER NOT NULL DEFAULT 0;

-- Mail that was forwarded, or could not be. Keyed by Message-ID rather than by row: the same
-- mail stored again (moved by another program, renumbered by the server, received by two
-- accounts) is not forwarded a second time.
CREATE TABLE home_forwards (
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    message_key TEXT NOT NULL,
    at          INTEGER NOT NULL,
    -- Why it was not forwarded, when the mail server refused it for good.
    error       TEXT,
    PRIMARY KEY (user_id, message_key)
);
