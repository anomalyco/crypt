CREATE TABLE profile(singleton INTEGER PRIMARY KEY CHECK(singleton=1),fixture INTEGER NOT NULL DEFAULT 0);
INSERT INTO profile(singleton) VALUES(1);
CREATE TABLE imap_accounts(a TEXT PRIMARY KEY REFERENCES accounts, host TEXT NOT NULL, port INTEGER NOT NULL,
    tls TEXT NOT NULL, username TEXT NOT NULL, test_ca TEXT, credential TEXT UNIQUE NOT NULL, fixture_file INTEGER NOT NULL,
    server_caps TEXT NOT NULL);
CREATE TABLE thread_alias(a TEXT, alias TEXT, cid TEXT, PRIMARY KEY(a,alias),
    FOREIGN KEY(a,cid) REFERENCES conversations(a,id) ON DELETE CASCADE);
CREATE INDEX alias_group ON thread_alias(a,cid);
PRAGMA user_version=2;
