PRAGMA foreign_keys = off;
CREATE TABLE "new_depaper_sessions" (
  "key_hash" TEXT PRIMARY KEY,
  "user_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_sessions_user_id" REFERENCES "depaper_users" ("id") ON DELETE CASCADE ON UPDATE NO ACTION,
  "created_at" BIGINT NOT NULL,
  "expires_at" BIGINT NOT NULL
);
INSERT INTO "new_depaper_sessions" ("key_hash", "user_id", "created_at", "expires_at") SELECT "key_hash", "user_id", "created_at", "expires_at" FROM "depaper_sessions";
DROP TABLE "depaper_sessions";
ALTER TABLE "new_depaper_sessions" RENAME TO "depaper_sessions";
CREATE INDEX "depaper_sessions_user" ON "depaper_sessions" ("user_id");
CREATE INDEX "depaper_sessions_expiry" ON "depaper_sessions" ("expires_at");
PRAGMA foreign_keys = on;
