CREATE TABLE "depaper_job_runs" (
  "job" TEXT NOT NULL,
  "due_at" BIGINT NOT NULL,
  PRIMARY KEY ("job", "due_at")
);
