CREATE TABLE demo(singleton INTEGER PRIMARY KEY CHECK(singleton=1), seed INTEGER NOT NULL,
    epoch_ms INTEGER NOT NULL, offset_s INTEGER NOT NULL, scale INTEGER NOT NULL);
CREATE TABLE accounts(id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, identity_name TEXT NOT NULL,
    endpoint TEXT, hue REAL NOT NULL, filing TEXT NOT NULL, archivable INTEGER NOT NULL);
CREATE TABLE collections(a TEXT REFERENCES accounts, id TEXT, name TEXT NOT NULL, role TEXT NOT NULL,
    PRIMARY KEY(a,id));
CREATE INDEX by_role ON collections(a,role);
CREATE TABLE conversations(a TEXT REFERENCES accounts, id TEXT, title TEXT NOT NULL, last_ms INTEGER NOT NULL,
    category TEXT NOT NULL, team INTEGER NOT NULL, PRIMARY KEY(a,id));
CREATE INDEX by_date ON conversations(last_ms DESC,a,id);
CREATE TABLE entries(row_id INTEGER PRIMARY KEY, a TEXT NOT NULL, id TEXT NOT NULL, conversation TEXT NOT NULL,
    author TEXT NOT NULL, endpoint TEXT, date_ms INTEGER NOT NULL, preview TEXT NOT NULL, unread INTEGER NOT NULL,
    starred INTEGER NOT NULL, quote_by TEXT, quote_text TEXT, size_estimate INTEGER, UNIQUE(a,id),
    FOREIGN KEY(a,conversation) REFERENCES conversations(a,id) ON DELETE CASCADE);
CREATE INDEX in_thread ON entries(a,conversation,date_ms,id);
CREATE TABLE recipients(a TEXT, entry TEXT, role TEXT, ordinal INTEGER, name TEXT NOT NULL, endpoint TEXT,
    PRIMARY KEY(a,entry,role,ordinal), FOREIGN KEY(a,entry) REFERENCES entries(a,id) ON DELETE CASCADE);
CREATE TABLE invites(a TEXT, entry TEXT, title TEXT, start_ms INTEGER, end_ms INTEGER, location TEXT,
    PRIMARY KEY(a,entry), FOREIGN KEY(a,entry) REFERENCES entries(a,id) ON DELETE CASCADE);
CREATE TABLE parts(a TEXT, entry TEXT, id TEXT, mime TEXT NOT NULL, filename TEXT, size INTEGER NOT NULL,
    downloadable INTEGER NOT NULL, original BLOB, readable TEXT, PRIMARY KEY(a,entry,id),
    FOREIGN KEY(a,entry) REFERENCES entries(a,id) ON DELETE CASCADE);
CREATE TABLE memberships(a TEXT, entry TEXT, box TEXT, PRIMARY KEY(a,entry,box),
    FOREIGN KEY(a,entry) REFERENCES entries(a,id) ON DELETE CASCADE, FOREIGN KEY(a,box) REFERENCES collections);
CREATE INDEX in_scope ON memberships(box,a,entry);
CREATE TABLE checkpoints(a TEXT REFERENCES accounts, stream TEXT, checkpoint TEXT, continuation TEXT, PRIMARY KEY(a,stream));
CREATE TABLE ops(id INTEGER PRIMARY KEY, a TEXT REFERENCES accounts NOT NULL, conversation TEXT NOT NULL,
    verb TEXT NOT NULL CHECK(verb IN ('archive','restore')), state TEXT NOT NULL CHECK(state IN ('queued','applied','canceled')),
    inverse_of INTEGER REFERENCES ops, UNIQUE(a,id));
CREATE INDEX pending ON ops(a,state,id);
CREATE UNIQUE INDEX active_inverse ON ops(inverse_of) WHERE state!='canceled';
CREATE TABLE patches(a TEXT, op INTEGER, entry TEXT, box TEXT, prior INTEGER NOT NULL, desired INTEGER NOT NULL,
    PRIMARY KEY(a,op,entry,box), FOREIGN KEY(a,op) REFERENCES ops(a,id), FOREIGN KEY(a,box) REFERENCES collections);
-- Pending fields mask the observed base. Canceling the op uncovers the base without replacing a thread.
CREATE VIEW effective AS WITH pending AS (
    SELECT p.*,row_number() OVER(PARTITION BY p.a,p.entry,p.box ORDER BY p.op DESC) AS n
    FROM patches p JOIN ops o ON o.a=p.a AND o.id=p.op WHERE o.state='queued'
)
SELECT m.a,m.entry,m.box FROM memberships m WHERE NOT EXISTS (
    SELECT 1 FROM pending p WHERE (p.a,p.entry,p.box)=(m.a,m.entry,m.box))
UNION ALL SELECT a,entry,box FROM pending WHERE n=1 AND desired=1;
PRAGMA user_version=1;
