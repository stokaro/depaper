CREATE TABLE "depaper_installation" (
  "id" BIGINT PRIMARY KEY CHECK (id = 1),
  "uuid" TEXT NOT NULL,
  "created_at" BIGINT NOT NULL,
  "created_by_version" TEXT NOT NULL
);
