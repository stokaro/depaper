ALTER TABLE "depaper_sessions" DROP CONSTRAINT "fk_depaper_sessions_user_id";
DROP INDEX "depaper_sessions_expiry";
DROP INDEX "depaper_sessions_user";
DROP TABLE "depaper_sessions";
