-- 和 M1 共享追加日志与命令序号，在新库中不建立已经退役的旧投影。
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
CREATE TABLE IF NOT EXISTS events(
 seq INTEGER PRIMARY KEY, stream_kind TEXT NOT NULL, stream_id TEXT,
 type TEXT NOT NULL,payload BLOB NOT NULL, command_id TEXT NOT NULL,actor TEXT NOT NULL,at INTEGER NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS events_by_stream ON events(stream_kind,stream_id,seq);
CREATE TABLE IF NOT EXISTS commands(
 command_id TEXT PRIMARY KEY,first_seq INTEGER NOT NULL,last_seq INTEGER NOT NULL,at INTEGER NOT NULL
) STRICT;
CREATE TABLE ade_results(
 command_id TEXT PRIMARY KEY REFERENCES commands(command_id), response BLOB NOT NULL
) STRICT;
CREATE TABLE ade_projection(
 collection TEXT NOT NULL,id TEXT NOT NULL,value BLOB NOT NULL,seq INTEGER NOT NULL REFERENCES events(seq),
 PRIMARY KEY(collection,id)
) STRICT;
CREATE TABLE ade_records(
 seq INTEGER PRIMARY KEY REFERENCES events(seq), task TEXT NOT NULL, message TEXT NOT NULL UNIQUE,
 data BLOB NOT NULL
) STRICT;
CREATE INDEX ade_timeline ON ade_records(task,seq DESC);
CREATE TABLE ade_outbox(
 id TEXT PRIMARY KEY,task TEXT NOT NULL, data BLOB NOT NULL, delivery TEXT NOT NULL,
 consumption TEXT NOT NULL, updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX ade_outbox_task ON ade_outbox(task,delivery);
CREATE TABLE ade_checkpoints (
 task TEXT NOT NULL,id TEXT PRIMARY KEY,role TEXT NOT NULL,body TEXT NOT NULL,at INTEGER NOT NULL
) STRICT;
CREATE VIEW ade_tasks AS SELECT id,value,seq FROM ade_projection WHERE collection='tasks';
CREATE VIEW ade_letters AS SELECT id,value,seq FROM ade_projection WHERE collection='letters';
CREATE VIEW ade_deliveries AS SELECT id,value,seq FROM ade_projection WHERE collection='deliveries';

