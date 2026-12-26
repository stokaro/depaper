CREATE TABLE "depaper_unfinished_moves" (
  "document_id" BIGINT PRIMARY KEY NOT NULL,
  "mark" BIGINT,
  "waits" BOOLEAN NOT NULL DEFAULT false,
  "note" TEXT,
  "old_names" TEXT
);
ALTER TABLE "depaper_documents" ADD COLUMN "moved_at" BIGINT;
ALTER TABLE "depaper_documents" ADD COLUMN "modified_before_move" BIGINT;
