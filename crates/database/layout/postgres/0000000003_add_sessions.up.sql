CREATE TABLE "depaper_sessions" (
  "key_hash" VARCHAR(64) PRIMARY KEY NOT NULL,
  "user_id" BIGINT NOT NULL,
  "created_at" BIGINT NOT NULL,
  "expires_at" BIGINT NOT NULL
);
CREATE INDEX "depaper_sessions_expiry" ON "depaper_sessions" ("expires_at");
CREATE INDEX "depaper_sessions_user" ON "depaper_sessions" ("user_id");
ALTER TABLE "depaper_sessions" ADD CONSTRAINT "fk_depaper_sessions_user_id" FOREIGN KEY ("user_id") REFERENCES "depaper_users"("id") ON DELETE CASCADE;
