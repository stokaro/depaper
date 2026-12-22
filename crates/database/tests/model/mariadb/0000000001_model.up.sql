CREATE TABLE IF NOT EXISTS `model_correspondents` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(128) NOT NULL,
  `name_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `model_groups` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(150) NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `model_users` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(150) NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `model_documents` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `title` VARCHAR(128) NOT NULL,
  `created` DATE NOT NULL,
  `added_at` BIGINT NOT NULL,
  `correspondent_id` BIGINT,
  `owner_id` BIGINT,
  `archive_serial_number` BIGINT,
  `mime_type` VARCHAR(255) NOT NULL,
  `deleted_at` BIGINT
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `model_document_group_grants` (
  `document_id` BIGINT NOT NULL,
  `group_id` BIGINT NOT NULL,
  `can_change` BOOLEAN NOT NULL,
  PRIMARY KEY (`document_id`, `group_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `model_document_texts` (
  `document_id` BIGINT PRIMARY KEY,
  `content` LONGTEXT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `model_document_user_grants` (
  `document_id` BIGINT NOT NULL,
  `user_id` BIGINT NOT NULL,
  `can_change` BOOLEAN NOT NULL,
  PRIMARY KEY (`document_id`, `user_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `model_field_values` (
  `document_id` BIGINT NOT NULL,
  `field_id` BIGINT NOT NULL,
  `amount` DOUBLE PRECISION,
  PRIMARY KEY (`document_id`, `field_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `model_tags` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(128) NOT NULL,
  `owner_id` BIGINT,
  `owner_key` BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `model_document_tags` (
  `document_id` BIGINT NOT NULL,
  `tag_id` BIGINT NOT NULL,
  PRIMARY KEY (`document_id`, `tag_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `model_user_groups` (
  `user_id` BIGINT NOT NULL,
  `group_id` BIGINT NOT NULL,
  PRIMARY KEY (`user_id`, `group_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE INDEX IF NOT EXISTS `model_correspondents_sort` ON `model_correspondents` (`name_sort`, `id`);
CREATE INDEX IF NOT EXISTS `model_document_group_grants_group` ON `model_document_group_grants` (`group_id`, `document_id`);
CREATE INDEX IF NOT EXISTS `model_document_tags_tag` ON `model_document_tags` (`tag_id`, `document_id`);
CREATE INDEX IF NOT EXISTS `model_document_user_grants_user` ON `model_document_user_grants` (`user_id`, `document_id`);
CREATE INDEX IF NOT EXISTS `model_documents_correspondent` ON `model_documents` (`correspondent_id`);
CREATE INDEX IF NOT EXISTS `model_documents_created` ON `model_documents` (`created`, `id`);
CREATE INDEX IF NOT EXISTS `model_documents_owner` ON `model_documents` (`owner_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `model_documents_serial_number` ON `model_documents` (`archive_serial_number`);
CREATE INDEX IF NOT EXISTS `model_field_values_field` ON `model_field_values` (`field_id`, `amount`, `document_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `model_tags_name` ON `model_tags` (`name`, `owner_key`);
CREATE INDEX IF NOT EXISTS `model_user_groups_group` ON `model_user_groups` (`group_id`, `user_id`);
ALTER TABLE `model_document_group_grants` ADD CONSTRAINT `fk_model_document_group_grants_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `model_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `model_document_group_grants` ADD CONSTRAINT `fk_model_document_group_grants_group_id` FOREIGN KEY IF NOT EXISTS (`group_id`) REFERENCES `model_groups`(`id`) ON DELETE CASCADE;
ALTER TABLE `model_document_tags` ADD CONSTRAINT `fk_model_document_tags_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `model_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `model_document_tags` ADD CONSTRAINT `fk_model_document_tags_tag_id` FOREIGN KEY IF NOT EXISTS (`tag_id`) REFERENCES `model_tags`(`id`) ON DELETE CASCADE;
ALTER TABLE `model_document_texts` ADD CONSTRAINT `fk_model_document_texts_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `model_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `model_document_user_grants` ADD CONSTRAINT `fk_model_document_user_grants_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `model_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `model_document_user_grants` ADD CONSTRAINT `fk_model_document_user_grants_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `model_users`(`id`) ON DELETE CASCADE;
ALTER TABLE `model_documents` ADD CONSTRAINT `fk_model_documents_correspondent_id` FOREIGN KEY IF NOT EXISTS (`correspondent_id`) REFERENCES `model_correspondents`(`id`) ON DELETE SET NULL;
ALTER TABLE `model_documents` ADD CONSTRAINT `fk_model_documents_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `model_users`(`id`) ON DELETE SET NULL;
ALTER TABLE `model_field_values` ADD CONSTRAINT `fk_model_field_values_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `model_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `model_tags` ADD CONSTRAINT `fk_model_tags_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `model_users`(`id`);
ALTER TABLE `model_user_groups` ADD CONSTRAINT `fk_model_user_groups_group_id` FOREIGN KEY IF NOT EXISTS (`group_id`) REFERENCES `model_groups`(`id`) ON DELETE CASCADE;
ALTER TABLE `model_user_groups` ADD CONSTRAINT `fk_model_user_groups_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `model_users`(`id`) ON DELETE CASCADE;
