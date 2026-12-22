CREATE TABLE "depaper_installation" (
  "id" BIGINT PRIMARY KEY NOT NULL CONSTRAINT "depaper_installation_id_check" CHECK (id = 1),
  "uuid" VARCHAR(36) NOT NULL,
  "created_at" BIGINT NOT NULL,
  "created_by_version" VARCHAR(32) NOT NULL
);
