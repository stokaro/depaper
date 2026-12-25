CREATE TABLE "depaper_folder_files" (
  "id" BIGSERIAL PRIMARY KEY NOT NULL,
  "path_key" VARCHAR(64) NOT NULL,
  "folder" TEXT NOT NULL,
  "path" TEXT NOT NULL,
  "identity" VARCHAR(255) NOT NULL,
  "checksum" VARCHAR(64),
  "state" VARCHAR(20) NOT NULL
);
CREATE UNIQUE INDEX "depaper_folder_files_path_key" ON "depaper_folder_files" ("path_key");
