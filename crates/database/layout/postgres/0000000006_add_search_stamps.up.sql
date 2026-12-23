CREATE TABLE "depaper_search_stamps" (
  "document_id" BIGINT PRIMARY KEY NOT NULL,
  "stamp" BIGINT NOT NULL
);
CREATE INDEX "depaper_search_stamps_stamp" ON "depaper_search_stamps" ("stamp");
DROP TABLE "depaper_search_updates";
