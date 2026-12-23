CREATE TABLE "depaper_search_updates" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "document_id" BIGINT NOT NULL
);
DROP INDEX "depaper_search_stamps_stamp";
DROP TABLE "depaper_search_stamps";
