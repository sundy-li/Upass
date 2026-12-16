CREATE TABLE IF NOT EXISTS vault_stats(slot TEXT PRIMARY KEY, rev INTEGER NOT NULL, items INTEGER, modified INTEGER);
CREATE TABLE IF NOT EXISTS slots(id TEXT PRIMARY KEY, auth BLOB NOT NULL, head INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS versions(slot TEXT, rev INTEGER, body BLOB NOT NULL, PRIMARY KEY(slot,rev));
CREATE TABLE IF NOT EXISTS members(id TEXT PRIMARY KEY, slot TEXT NOT NULL, auth BLOB NOT NULL, role TEXT NOT NULL, UNIQUE(slot,auth));
CREATE TABLE IF NOT EXISTS device_info(id TEXT PRIMARY KEY, name TEXT, added INTEGER);
CREATE TABLE IF NOT EXISTS device_sync(id TEXT PRIMARY KEY, last_sync INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS invites(slot TEXT PRIMARY KEY, auth BLOB UNIQUE, owner BLOB, role TEXT, expires INTEGER, device TEXT, member BLOB, code TEXT);
CREATE TABLE IF NOT EXISTS service_grants(id TEXT PRIMARY KEY, sealed BLOB NOT NULL, expires INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS service_inventory(id TEXT PRIMARY KEY, task TEXT, registered INTEGER, expires INTEGER NOT NULL, revoked INTEGER);
INSERT OR IGNORE INTO service_inventory(id,expires) SELECT id,expires FROM service_grants;
CREATE TABLE IF NOT EXISTS service_accounts(name TEXT PRIMARY KEY, created INTEGER NOT NULL, disabled INTEGER);
CREATE TABLE IF NOT EXISTS service_bindings(grant_id TEXT PRIMARY KEY, account TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS github_policy(grant_id TEXT PRIMARY KEY, repository_id TEXT NOT NULL, workflow_ref TEXT NOT NULL, sealed BLOB);
CREATE TRIGGER IF NOT EXISTS github_revoke AFTER DELETE ON service_grants BEGIN
 UPDATE github_policy SET sealed=NULL WHERE grant_id=OLD.id;
END;
CREATE TABLE IF NOT EXISTS github_uses(jti TEXT PRIMARY KEY, expires INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS service_rotations(new_id TEXT PRIMARY KEY, old_id TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS rotations_old ON service_rotations(old_id);
CREATE INDEX IF NOT EXISTS bindings_account ON service_bindings(account);
CREATE TABLE IF NOT EXISTS service_events(seq INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, action TEXT NOT NULL, account TEXT, grant_id TEXT);
CREATE TRIGGER IF NOT EXISTS service_revocation AFTER UPDATE OF revoked ON service_inventory
WHEN OLD.revoked IS NULL AND NEW.revoked IS NOT NULL BEGIN
 INSERT INTO service_events(at,action,account,grant_id) VALUES(NEW.revoked,'revoked',(SELECT account FROM service_bindings WHERE grant_id=NEW.id),NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS bound_service_events AFTER INSERT ON service_events BEGIN
 DELETE FROM service_events WHERE seq <= NEW.seq - 10000;
END;
