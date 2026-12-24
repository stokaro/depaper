CREATE TABLE "depaper_live_events" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "created_at" BIGINT NOT NULL,
  "event" TEXT NOT NULL
);
CREATE INDEX "depaper_live_events_created" ON "depaper_live_events" ("created_at");
