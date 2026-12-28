CREATE TABLE IF NOT EXISTS `depaper_provider_sign_ins` (
  `key_hash` VARCHAR(64) PRIMARY KEY,
  `details` LONGTEXT NOT NULL,
  `expires_at` BIGINT NOT NULL
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE INDEX IF NOT EXISTS `depaper_provider_sign_ins_expiry` ON `depaper_provider_sign_ins` (`expires_at`);
