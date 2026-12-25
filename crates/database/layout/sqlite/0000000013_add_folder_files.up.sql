CREATE TABLE "depaper_folder_files" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "path_key" TEXT NOT NULL,
  "folder" TEXT NOT NULL,
  "path" TEXT NOT NULL,
  "identity" TEXT NOT NULL,
  "checksum" TEXT,
  "state" TEXT NOT NULL
);
CREATE UNIQUE INDEX "depaper_folder_files_path_key" ON "depaper_folder_files" ("path_key");
