CREATE TABLE "depaper_search_updates" (
  "id" BIGSERIAL PRIMARY KEY NOT NULL,
  "document_id" bigint CONSTRAINT "depaper_search_updates_document_id_not_null" NOT NULL
);
DROP INDEX "depaper_search_stamps_stamp";
DROP TABLE "depaper_search_stamps";
