PRAGMA foreign_keys = off;
CREATE TABLE "new_depaper_documents" (
  "id" INTEGER PRIMARY KEY,
  "title" TEXT NOT NULL,
  "title_fold" TEXT NOT NULL,
  "title_sort" TEXT NOT NULL,
  "created" DATE NOT NULL,
  "added_at" BIGINT NOT NULL,
  "modified_at" BIGINT NOT NULL,
  "deleted_at" BIGINT,
  "correspondent_id" BIGINT CONSTRAINT "fk_depaper_documents_correspondent_id" REFERENCES "depaper_correspondents" ("id") ON DELETE SET NULL ON UPDATE NO ACTION,
  "document_type_id" BIGINT CONSTRAINT "fk_depaper_documents_document_type_id" REFERENCES "depaper_document_types" ("id") ON DELETE SET NULL ON UPDATE NO ACTION,
  "storage_path_id" BIGINT CONSTRAINT "fk_depaper_documents_storage_path_id" REFERENCES "depaper_storage_paths" ("id") ON DELETE SET NULL ON UPDATE NO ACTION,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_documents_owner_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL ON UPDATE NO ACTION,
  "archive_serial_number" BIGINT,
  "current_file_id" BIGINT NOT NULL,
  "last_version_number" INTEGER NOT NULL
);
INSERT INTO "new_depaper_documents" ("id", "title", "title_fold", "title_sort", "created", "added_at", "modified_at", "deleted_at", "correspondent_id", "document_type_id", "storage_path_id", "owner_id", "archive_serial_number", "current_file_id", "last_version_number") SELECT "id", "title", "title_fold", "title_sort", "created", "added_at", "modified_at", "deleted_at", "correspondent_id", "document_type_id", "storage_path_id", "owner_id", "archive_serial_number", "current_file_id", "last_version_number" FROM "depaper_documents";
DROP TABLE "depaper_documents";
ALTER TABLE "new_depaper_documents" RENAME TO "depaper_documents";
CREATE INDEX "depaper_documents_title" ON "depaper_documents" ("title_sort", "id");
CREATE INDEX "depaper_documents_storage_path" ON "depaper_documents" ("storage_path_id");
CREATE UNIQUE INDEX "depaper_documents_serial_number" ON "depaper_documents" ("archive_serial_number");
CREATE INDEX "depaper_documents_owner" ON "depaper_documents" ("owner_id");
CREATE INDEX "depaper_documents_modified" ON "depaper_documents" ("modified_at", "id");
CREATE INDEX "depaper_documents_document_type" ON "depaper_documents" ("document_type_id");
CREATE INDEX "depaper_documents_deleted" ON "depaper_documents" ("deleted_at");
CREATE UNIQUE INDEX "depaper_documents_current_file" ON "depaper_documents" ("current_file_id");
CREATE INDEX "depaper_documents_created" ON "depaper_documents" ("created", "id");
CREATE INDEX "depaper_documents_correspondent" ON "depaper_documents" ("correspondent_id");
CREATE INDEX "depaper_documents_added" ON "depaper_documents" ("added_at", "id");
DROP TABLE "depaper_unfinished_moves";
PRAGMA foreign_keys = on;
