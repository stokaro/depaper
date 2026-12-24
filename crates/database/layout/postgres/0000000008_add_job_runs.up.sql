CREATE TABLE "depaper_job_runs" (
  "job" VARCHAR(50) NOT NULL,
  "due_at" BIGINT NOT NULL,
  PRIMARY KEY ("job", "due_at")
);
