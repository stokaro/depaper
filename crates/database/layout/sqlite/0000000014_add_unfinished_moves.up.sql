CREATE TABLE "depaper_unfinished_moves" (
  "document_id" INTEGER PRIMARY KEY,
  "mark" BIGINT,
  "waits" INTEGER NOT NULL DEFAULT 0,
  "note" TEXT,
  "old_names" TEXT
);
ALTER TABLE "depaper_documents" ADD COLUMN "moved_at" BIGINT;
ALTER TABLE "depaper_documents" ADD COLUMN "modified_before_move" BIGINT;
