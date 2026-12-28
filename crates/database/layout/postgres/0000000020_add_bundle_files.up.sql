CREATE TABLE "depaper_unfinished_bundle_files" (
  "path" VARCHAR(512) PRIMARY KEY NOT NULL,
  "file_checksum" VARCHAR(64) NOT NULL
);
ALTER TABLE "depaper_share_link_bundles" ADD COLUMN "packing" BIGINT NOT NULL DEFAULT 0;
ALTER TABLE "depaper_share_link_bundles" ADD COLUMN "file_checksum" VARCHAR(64);
ALTER TABLE "depaper_share_link_bundles" ADD COLUMN "packed_files" TEXT;
