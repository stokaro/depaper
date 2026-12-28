CREATE TABLE "depaper_unfinished_bundle_files" (
  "path" TEXT NOT NULL PRIMARY KEY,
  "file_checksum" TEXT NOT NULL
);
ALTER TABLE "depaper_share_link_bundles" ADD COLUMN "packing" BIGINT NOT NULL DEFAULT 0;
ALTER TABLE "depaper_share_link_bundles" ADD COLUMN "file_checksum" TEXT;
ALTER TABLE "depaper_share_link_bundles" ADD COLUMN "packed_files" TEXT;
