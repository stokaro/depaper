CREATE TABLE "depaper_provider_sign_ins" (
  "key_hash" VARCHAR(64) PRIMARY KEY NOT NULL,
  "details" TEXT NOT NULL,
  "expires_at" BIGINT NOT NULL
);
CREATE INDEX "depaper_provider_sign_ins_expiry" ON "depaper_provider_sign_ins" ("expires_at");
