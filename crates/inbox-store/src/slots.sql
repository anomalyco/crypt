CREATE TABLE projection_dirty(a TEXT,id TEXT,PRIMARY KEY(a,id)) WITHOUT ROWID;
CREATE TABLE scope_slot(scope TEXT,a TEXT,id TEXT,kind TEXT,team INTEGER,invite INTEGER,u INTEGER,f INTEGER,date INTEGER,PRIMARY KEY(scope,a,id)) WITHOUT ROWID;
CREATE INDEX slot_entity ON scope_slot(a,id);
CREATE INDEX slot_kind ON scope_slot(scope,kind,date DESC,a,id);
CREATE INDEX slot_date ON scope_slot(scope,date DESC,a,id);
CREATE TABLE projection_zone(offset_ms INTEGER NOT NULL);
INSERT INTO projection_zone VALUES(0);
CREATE TABLE scope_tally(scope TEXT,a TEXT,kind TEXT,team INTEGER,invite INTEGER,u INTEGER,day INTEGER,n INTEGER,PRIMARY KEY(scope,a,kind,team,invite,u,day)) WITHOUT ROWID;
CREATE TRIGGER tally_add AFTER INSERT ON scope_slot BEGIN
 INSERT INTO scope_tally SELECT new.scope,new.a,new.kind,new.team,new.invite,new.u,new.date-(((new.date+offset_ms)%86400000+86400000)%86400000),1 FROM projection_zone WHERE true ON CONFLICT DO UPDATE SET n=n+1; END;
CREATE TRIGGER tally_sub AFTER DELETE ON scope_slot BEGIN
 UPDATE scope_tally SET n=n-1 WHERE (scope,a,kind,team,invite,u,day)=(old.scope,old.a,old.kind,old.team,old.invite,old.u,old.date-(((old.date+(SELECT offset_ms FROM projection_zone))%86400000+86400000)%86400000));
 DELETE FROM scope_tally WHERE (scope,a,kind,team,invite,u,day)=(old.scope,old.a,old.kind,old.team,old.invite,old.u,old.date-(((old.date+(SELECT offset_ms FROM projection_zone))%86400000+86400000)%86400000)) AND n=0; END;
CREATE TRIGGER dirty_conv_i AFTER INSERT ON conversations BEGIN INSERT INTO projection_dirty VALUES(new.a,new.id) ON CONFLICT DO NOTHING; END;
CREATE TRIGGER dirty_conv_d AFTER DELETE ON conversations BEGIN INSERT INTO projection_dirty VALUES(old.a,old.id) ON CONFLICT DO NOTHING; END;
CREATE TRIGGER dirty_conv_u AFTER UPDATE ON conversations BEGIN INSERT INTO projection_dirty VALUES(new.a,new.id) ON CONFLICT DO NOTHING; END;
CREATE TRIGGER dirty_entry_u AFTER UPDATE OF unread,starred,conversation ON entries BEGIN
 INSERT INTO projection_dirty VALUES(old.a,old.conversation) ON CONFLICT DO NOTHING; INSERT INTO projection_dirty VALUES(new.a,new.conversation) ON CONFLICT DO NOTHING; END;
CREATE TRIGGER dirty_mem_i AFTER INSERT ON memberships BEGIN INSERT INTO projection_dirty SELECT a,conversation FROM entries WHERE (a,id)=(new.a,new.entry) ON CONFLICT DO NOTHING; END;
CREATE TRIGGER dirty_mem_d AFTER DELETE ON memberships BEGIN INSERT INTO projection_dirty SELECT a,conversation FROM entries WHERE (a,id)=(old.a,old.entry) ON CONFLICT DO NOTHING; END;
CREATE TRIGGER dirty_patch AFTER INSERT ON patches BEGIN INSERT INTO projection_dirty SELECT a,conversation FROM entries WHERE (a,id)=(new.a,new.entry) ON CONFLICT DO NOTHING; END;
CREATE TRIGGER dirty_op AFTER UPDATE OF state ON ops BEGIN INSERT INTO projection_dirty VALUES(new.a,new.conversation) ON CONFLICT DO NOTHING; END;
CREATE TRIGGER dirty_role AFTER UPDATE OF role ON collections WHEN new.role!=old.role BEGIN INSERT INTO projection_dirty SELECT a,id FROM conversations WHERE a=new.a ON CONFLICT DO NOTHING; END;
INSERT INTO projection_dirty SELECT a,id FROM conversations;
