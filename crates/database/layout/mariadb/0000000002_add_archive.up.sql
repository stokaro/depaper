CREATE TABLE IF NOT EXISTS `depaper_configuration` (
  `name` VARCHAR(64) PRIMARY KEY,
  `value` TEXT NOT NULL
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_custom_fields` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(128) NOT NULL,
  `name_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL,
  `name_fold` VARCHAR(384) NOT NULL,
  `data_type` VARCHAR(50) NOT NULL,
  `extra_data` LONGTEXT,
  `created_at` BIGINT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_groups` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(150) NOT NULL,
  `name_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL,
  `name_fold` VARCHAR(450) NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_group_permissions` (
  `group_id` BIGINT NOT NULL,
  `code` VARCHAR(100) NOT NULL,
  PRIMARY KEY (`group_id`, `code`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_object_group_grants` (
  `object_kind` VARCHAR(32) NOT NULL,
  `object_id` BIGINT NOT NULL,
  `group_id` BIGINT NOT NULL,
  `can_view` BOOLEAN NOT NULL,
  `can_change` BOOLEAN NOT NULL,
  `can_delete` BOOLEAN NOT NULL,
  PRIMARY KEY (`object_kind`, `object_id`, `group_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_users` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `username` VARCHAR(150) NOT NULL,
  `username_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL,
  `username_fold` VARCHAR(450) NOT NULL,
  `email` VARCHAR(254) NOT NULL,
  `password_hash` VARCHAR(255) NOT NULL,
  `first_name` VARCHAR(150) NOT NULL,
  `last_name` VARCHAR(150) NOT NULL,
  `is_active` BOOLEAN NOT NULL,
  `is_staff` BOOLEAN NOT NULL,
  `is_superuser` BOOLEAN NOT NULL,
  `is_internal` BOOLEAN NOT NULL,
  `joined_at` BIGINT NOT NULL,
  `last_login_at` BIGINT
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_api_tokens` (
  `user_id` BIGINT PRIMARY KEY,
  `token` VARCHAR(255) NOT NULL,
  `created_at` BIGINT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_correspondents` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(128) NOT NULL,
  `name_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL,
  `name_fold` VARCHAR(384) NOT NULL,
  `match_text` VARCHAR(256) NOT NULL,
  `match_algorithm` INTEGER NOT NULL,
  `match_ignores_case` BOOLEAN NOT NULL,
  `owner_id` BIGINT,
  `owner_key` BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_document_types` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(128) NOT NULL,
  `name_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL,
  `name_fold` VARCHAR(384) NOT NULL,
  `match_text` VARCHAR(256) NOT NULL,
  `match_algorithm` INTEGER NOT NULL,
  `match_ignores_case` BOOLEAN NOT NULL,
  `owner_id` BIGINT,
  `owner_key` BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_history_entries` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `object_kind` VARCHAR(50) NOT NULL,
  `object_id` BIGINT NOT NULL,
  `document_id` BIGINT,
  `field_id` BIGINT,
  `action` VARCHAR(16) NOT NULL,
  `recorded_at` BIGINT NOT NULL,
  `actor_id` BIGINT,
  `remote_address` VARCHAR(45),
  `changes` LONGTEXT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_mail_accounts` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(256) NOT NULL,
  `imap_server` VARCHAR(256) NOT NULL,
  `imap_port` INTEGER,
  `imap_security` INTEGER NOT NULL,
  `username` VARCHAR(256) NOT NULL,
  `password` TEXT NOT NULL,
  `is_token` BOOLEAN NOT NULL,
  `refresh_token` TEXT,
  `token_expires_at` BIGINT,
  `character_set` VARCHAR(256) NOT NULL,
  `account_type` INTEGER NOT NULL,
  `owner_id` BIGINT
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_mail_rules` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `account_id` BIGINT NOT NULL,
  `name` VARCHAR(256) NOT NULL,
  `position` INTEGER NOT NULL,
  `is_enabled` BOOLEAN NOT NULL,
  `folder` VARCHAR(256) NOT NULL,
  `filter_from` VARCHAR(256),
  `filter_to` VARCHAR(256),
  `filter_subject` VARCHAR(256),
  `filter_body` VARCHAR(256),
  `filter_attachment_filename_include` VARCHAR(256),
  `filter_attachment_filename_exclude` VARCHAR(256),
  `maximum_age_days` INTEGER NOT NULL,
  `attachment_type` INTEGER NOT NULL,
  `consumption_scope` INTEGER NOT NULL,
  `pdf_layout` INTEGER NOT NULL,
  `action` INTEGER NOT NULL,
  `action_parameter` VARCHAR(256),
  `assign_title_from` INTEGER NOT NULL,
  `assign_correspondent_from` INTEGER NOT NULL,
  `assign_correspondent_id` BIGINT,
  `assign_document_type_id` BIGINT,
  `assign_owner_from_rule` BOOLEAN NOT NULL,
  `stop_processing` BOOLEAN NOT NULL,
  `owner_id` BIGINT,
  `owner_key` BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_object_user_grants` (
  `object_kind` VARCHAR(32) NOT NULL,
  `object_id` BIGINT NOT NULL,
  `user_id` BIGINT NOT NULL,
  `can_view` BOOLEAN NOT NULL,
  `can_change` BOOLEAN NOT NULL,
  `can_delete` BOOLEAN NOT NULL,
  PRIMARY KEY (`object_kind`, `object_id`, `user_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_processed_mails` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `rule_id` BIGINT NOT NULL,
  `folder` VARCHAR(256) NOT NULL,
  `uid` VARCHAR(256) NOT NULL,
  `uid_validity` VARCHAR(64),
  `subject` VARCHAR(256) NOT NULL,
  `received_at` BIGINT NOT NULL,
  `processed_at` BIGINT NOT NULL,
  `status` VARCHAR(256) NOT NULL,
  `error` TEXT,
  `owner_id` BIGINT
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_saved_views` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(128) NOT NULL,
  `name_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL,
  `name_fold` VARCHAR(384) NOT NULL,
  `name_copy` INTEGER NOT NULL,
  `icon` VARCHAR(64) NOT NULL,
  `sort_field` VARCHAR(128),
  `sort_reverse` BOOLEAN NOT NULL,
  `page_size` INTEGER,
  `display_mode` VARCHAR(128),
  `display_fields` TEXT,
  `owner_id` BIGINT,
  `owner_key` BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_saved_view_rules` (
  `saved_view_id` BIGINT NOT NULL,
  `position` INTEGER NOT NULL,
  `rule_type` INTEGER NOT NULL,
  `value` VARCHAR(255),
  PRIMARY KEY (`saved_view_id`, `position`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_second_factors` (
  `user_id` BIGINT NOT NULL,
  `kind` VARCHAR(20) NOT NULL,
  `secret` TEXT NOT NULL,
  `last_used_step` BIGINT,
  `created_at` BIGINT NOT NULL,
  `last_used_at` BIGINT,
  PRIMARY KEY (`user_id`, `kind`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_share_link_bundles` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `slug` VARCHAR(50) NOT NULL,
  `file_version` VARCHAR(50) NOT NULL,
  `created_at` BIGINT NOT NULL,
  `expires_at` BIGINT,
  `status` VARCHAR(50) NOT NULL,
  `size_bytes` BIGINT,
  `last_error` TEXT,
  `file_path` VARCHAR(512),
  `built_at` BIGINT,
  `owner_id` BIGINT
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_social_accounts` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `user_id` BIGINT NOT NULL,
  `provider` VARCHAR(200) NOT NULL,
  `provider_uid` VARCHAR(191) NOT NULL,
  `details` LONGTEXT NOT NULL,
  `linked_at` BIGINT NOT NULL,
  `last_login_at` BIGINT
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_storage_paths` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(128) NOT NULL,
  `name_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL,
  `name_fold` VARCHAR(384) NOT NULL,
  `path` TEXT NOT NULL,
  `match_text` VARCHAR(256) NOT NULL,
  `match_algorithm` INTEGER NOT NULL,
  `match_ignores_case` BOOLEAN NOT NULL,
  `owner_id` BIGINT,
  `owner_key` BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_documents` (
  `id` BIGINT PRIMARY KEY,
  `title` VARCHAR(128) NOT NULL,
  `title_fold` VARCHAR(384) NOT NULL,
  `title_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL,
  `created` DATE NOT NULL,
  `added_at` BIGINT NOT NULL,
  `modified_at` BIGINT NOT NULL,
  `deleted_at` BIGINT,
  `correspondent_id` BIGINT,
  `document_type_id` BIGINT,
  `storage_path_id` BIGINT,
  `owner_id` BIGINT,
  `archive_serial_number` BIGINT,
  `current_file_id` BIGINT NOT NULL,
  `last_version_number` INTEGER NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_custom_field_values` (
  `document_id` BIGINT NOT NULL,
  `field_id` BIGINT NOT NULL,
  `added_at` BIGINT NOT NULL,
  `is_empty` BOOLEAN NOT NULL,
  `text_value` LONGTEXT,
  `text_fold` LONGTEXT,
  `text_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin,
  `number_value` DOUBLE PRECISION,
  `date_value` DATE,
  `boolean_value` BOOLEAN,
  PRIMARY KEY (`document_id`, `field_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_document_files` (
  `id` BIGINT PRIMARY KEY,
  `document_id` BIGINT NOT NULL,
  `version_number` INTEGER NOT NULL,
  `version_label` VARCHAR(64),
  `added_at` BIGINT NOT NULL,
  `deleted_at` BIGINT,
  `mime_type` VARCHAR(256) NOT NULL,
  `checksum` VARCHAR(64) NOT NULL,
  `page_count` INTEGER,
  `original_name` VARCHAR(1024),
  `original_name_fold` LONGTEXT,
  `original_path` VARCHAR(1024),
  `archive_path` VARCHAR(1024),
  `archive_checksum` VARCHAR(64)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_document_barcodes` (
  `file_id` BIGINT NOT NULL,
  `position` INTEGER NOT NULL,
  `page` INTEGER NOT NULL,
  `value` TEXT NOT NULL,
  `format` VARCHAR(32) NOT NULL,
  PRIMARY KEY (`file_id`, `position`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_document_links` (
  `document_id` BIGINT NOT NULL,
  `field_id` BIGINT NOT NULL,
  `linked_document_id` BIGINT NOT NULL,
  `position` INTEGER NOT NULL,
  PRIMARY KEY (`document_id`, `field_id`, `linked_document_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_document_texts` (
  `file_id` BIGINT PRIMARY KEY,
  `content` LONGTEXT NOT NULL,
  `content_fold` LONGTEXT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_notes` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `document_id` BIGINT NOT NULL,
  `file_id` BIGINT,
  `author_id` BIGINT,
  `created_at` BIGINT NOT NULL,
  `format` VARCHAR(16) NOT NULL,
  `content` LONGTEXT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_ocr_templates` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(128) NOT NULL,
  `name_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL,
  `match_text` VARCHAR(256) NOT NULL,
  `match_algorithm` INTEGER NOT NULL,
  `match_ignores_case` BOOLEAN NOT NULL,
  `source_width` INTEGER NOT NULL,
  `source_height` INTEGER NOT NULL,
  `sample_document_id` BIGINT,
  `is_enabled` BOOLEAN NOT NULL,
  `combine_formats` TEXT NOT NULL,
  `created_at` BIGINT NOT NULL,
  `modified_at` BIGINT NOT NULL,
  `owner_id` BIGINT,
  `owner_key` BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_ocr_zones` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `template_id` BIGINT NOT NULL,
  `name` VARCHAR(128) NOT NULL,
  `target` VARCHAR(20) NOT NULL,
  `custom_field_id` BIGINT,
  `page` INTEGER,
  `x` INTEGER NOT NULL,
  `y` INTEGER NOT NULL,
  `width` INTEGER NOT NULL,
  `height` INTEGER NOT NULL,
  `source_width` INTEGER,
  `source_height` INTEGER,
  `ocr_language` VARCHAR(32) NOT NULL,
  `transform` VARCHAR(20) NOT NULL,
  `date_format` VARCHAR(64) NOT NULL,
  `validation_regex` VARCHAR(256) NOT NULL,
  `position` INTEGER NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_share_link_bundle_documents` (
  `bundle_id` BIGINT NOT NULL,
  `position` INTEGER NOT NULL,
  `document_id` BIGINT NOT NULL,
  `file_id` BIGINT,
  `file_key` BIGINT GENERATED ALWAYS AS (COALESCE(file_id, 0)) STORED,
  PRIMARY KEY (`bundle_id`, `position`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_share_links` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `document_id` BIGINT NOT NULL,
  `file_id` BIGINT,
  `slug` VARCHAR(50) NOT NULL,
  `file_version` VARCHAR(50) NOT NULL,
  `created_at` BIGINT NOT NULL,
  `expires_at` BIGINT,
  `owner_id` BIGINT
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_tags` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(128) NOT NULL,
  `name_sort` VARCHAR(255) COLLATE utf8mb4_nopad_bin NOT NULL,
  `name_fold` VARCHAR(384) NOT NULL,
  `color` VARCHAR(7) NOT NULL,
  `is_inbox_tag` BOOLEAN NOT NULL,
  `parent_id` BIGINT,
  `match_text` VARCHAR(256) NOT NULL,
  `match_algorithm` INTEGER NOT NULL,
  `match_ignores_case` BOOLEAN NOT NULL,
  `owner_id` BIGINT,
  `owner_key` BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_document_tags` (
  `document_id` BIGINT NOT NULL,
  `tag_id` BIGINT NOT NULL,
  PRIMARY KEY (`document_id`, `tag_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_mail_rule_tags` (
  `rule_id` BIGINT NOT NULL,
  `tag_id` BIGINT NOT NULL,
  PRIMARY KEY (`rule_id`, `tag_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_tasks` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `task_id` VARCHAR(72) NOT NULL,
  `kind` VARCHAR(50) NOT NULL,
  `trigger_source` VARCHAR(50) NOT NULL,
  `status` VARCHAR(30) NOT NULL,
  `created_at` BIGINT NOT NULL,
  `started_at` BIGINT,
  `finished_at` BIGINT,
  `duration_seconds` DOUBLE PRECISION,
  `wait_seconds` DOUBLE PRECISION,
  `input` LONGTEXT NOT NULL,
  `result` LONGTEXT,
  `private_input` LONGTEXT,
  `attempt` INTEGER NOT NULL,
  `claimed_by` VARCHAR(36),
  `file_name_fold` LONGTEXT,
  `message_fold` LONGTEXT,
  `document_id` BIGINT,
  `duplicate_of_id` BIGINT,
  `is_acknowledged` BOOLEAN NOT NULL,
  `owner_id` BIGINT
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_user_email_addresses` (
  `user_id` BIGINT NOT NULL,
  `email` VARCHAR(254) NOT NULL,
  `is_primary` BOOLEAN NOT NULL,
  `is_confirmed` BOOLEAN NOT NULL,
  `confirmed_email` VARCHAR(254) GENERATED ALWAYS AS (CASE WHEN is_confirmed THEN email END) STORED,
  PRIMARY KEY (`user_id`, `email`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_user_groups` (
  `user_id` BIGINT NOT NULL,
  `group_id` BIGINT NOT NULL,
  PRIMARY KEY (`user_id`, `group_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_user_permissions` (
  `user_id` BIGINT NOT NULL,
  `code` VARCHAR(100) NOT NULL,
  PRIMARY KEY (`user_id`, `code`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_user_preferences` (
  `user_id` BIGINT PRIMARY KEY,
  `settings` LONGTEXT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_workflows` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `name` VARCHAR(256) NOT NULL,
  `position` INTEGER NOT NULL,
  `is_enabled` BOOLEAN NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_workflow_actions` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `workflow_id` BIGINT,
  `position` INTEGER NOT NULL,
  `kind` INTEGER NOT NULL,
  `assign_title` TEXT,
  `assign_custom_field_values` LONGTEXT,
  `remove_all_tags` BOOLEAN NOT NULL,
  `remove_all_correspondents` BOOLEAN NOT NULL,
  `remove_all_document_types` BOOLEAN NOT NULL,
  `remove_all_storage_paths` BOOLEAN NOT NULL,
  `remove_all_custom_fields` BOOLEAN NOT NULL,
  `remove_all_owners` BOOLEAN NOT NULL,
  `remove_all_permissions` BOOLEAN NOT NULL,
  `passwords` TEXT,
  `ai_suggestion_fields` TEXT,
  `ai_create_missing` BOOLEAN NOT NULL,
  `ai_overwrite_existing` BOOLEAN NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_workflow_action_objects` (
  `action_id` BIGINT NOT NULL,
  `role` VARCHAR(40) NOT NULL,
  `object_kind` VARCHAR(32) NOT NULL,
  `object_id` BIGINT NOT NULL,
  PRIMARY KEY (`action_id`, `role`, `object_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_workflow_emails` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `action_id` BIGINT NOT NULL,
  `subject` VARCHAR(256) NOT NULL,
  `body` LONGTEXT NOT NULL,
  `recipients` TEXT NOT NULL,
  `include_document` BOOLEAN NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_workflow_runs` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `workflow_id` BIGINT NOT NULL,
  `document_id` BIGINT,
  `trigger_kind` INTEGER,
  `run_at` BIGINT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_workflow_triggers` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `workflow_id` BIGINT,
  `position` INTEGER NOT NULL,
  `kind` INTEGER NOT NULL,
  `sources` VARCHAR(16) NOT NULL,
  `filter_path` VARCHAR(256),
  `filter_filename` VARCHAR(256),
  `match_text` VARCHAR(256) NOT NULL,
  `match_algorithm` INTEGER NOT NULL,
  `match_ignores_case` BOOLEAN NOT NULL,
  `filter_custom_field_query` TEXT,
  `schedule_offset_days` INTEGER NOT NULL,
  `schedule_is_recurring` BOOLEAN NOT NULL,
  `schedule_interval_days` INTEGER NOT NULL,
  `schedule_date_field` VARCHAR(20) NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_workflow_trigger_objects` (
  `trigger_id` BIGINT NOT NULL,
  `role` VARCHAR(40) NOT NULL,
  `object_kind` VARCHAR(32) NOT NULL,
  `object_id` BIGINT NOT NULL,
  PRIMARY KEY (`trigger_id`, `role`, `object_id`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_workflow_webhooks` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `action_id` BIGINT NOT NULL,
  `url` VARCHAR(256) NOT NULL,
  `use_params` BOOLEAN NOT NULL,
  `as_json` BOOLEAN NOT NULL,
  `params` TEXT,
  `body` LONGTEXT,
  `headers` TEXT,
  `include_document` BOOLEAN NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
ALTER TABLE `depaper_installation` ADD COLUMN IF NOT EXISTS `takeover` VARCHAR(16);
ALTER TABLE `depaper_installation` ADD COLUMN IF NOT EXISTS `takeover_attempt` VARCHAR(36);
ALTER TABLE `depaper_installation` ADD COLUMN IF NOT EXISTS `takeover_started_at` BIGINT;
ALTER TABLE `depaper_installation` ADD COLUMN IF NOT EXISTS `takeover_finished_at` BIGINT;
ALTER TABLE `depaper_installation` ADD COLUMN IF NOT EXISTS `last_document_id` BIGINT NOT NULL DEFAULT 0;
ALTER TABLE `depaper_installation` ADD COLUMN IF NOT EXISTS `takeover_last_document_id` BIGINT;
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_api_tokens_token` ON `depaper_api_tokens` (`token`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_correspondents_name` ON `depaper_correspondents` (`name`, `owner_key`);
CREATE INDEX IF NOT EXISTS `depaper_correspondents_owner` ON `depaper_correspondents` (`owner_id`);
CREATE INDEX IF NOT EXISTS `depaper_correspondents_sort` ON `depaper_correspondents` (`name_sort`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_custom_field_values_date` ON `depaper_custom_field_values` (`field_id`, `date_value`);
CREATE INDEX IF NOT EXISTS `depaper_custom_field_values_number` ON `depaper_custom_field_values` (`field_id`, `number_value`);
CREATE INDEX IF NOT EXISTS `depaper_custom_field_values_text` ON `depaper_custom_field_values` (`field_id`, `text_sort`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_custom_fields_name` ON `depaper_custom_fields` (`name`);
CREATE INDEX IF NOT EXISTS `depaper_custom_fields_sort` ON `depaper_custom_fields` (`name_sort`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_document_files_archive_checksum` ON `depaper_document_files` (`archive_checksum`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_document_files_archive_path` ON `depaper_document_files` (`archive_path`);
CREATE INDEX IF NOT EXISTS `depaper_document_files_checksum` ON `depaper_document_files` (`checksum`);
CREATE INDEX IF NOT EXISTS `depaper_document_files_deleted` ON `depaper_document_files` (`deleted_at`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_document_files_original_path` ON `depaper_document_files` (`original_path`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_document_files_version` ON `depaper_document_files` (`document_id`, `version_number`);
CREATE INDEX IF NOT EXISTS `depaper_document_links_field` ON `depaper_document_links` (`field_id`);
CREATE INDEX IF NOT EXISTS `depaper_document_links_linked_document` ON `depaper_document_links` (`linked_document_id`, `field_id`);
CREATE INDEX IF NOT EXISTS `depaper_document_tags_tag` ON `depaper_document_tags` (`tag_id`, `document_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_document_types_name` ON `depaper_document_types` (`name`, `owner_key`);
CREATE INDEX IF NOT EXISTS `depaper_document_types_owner` ON `depaper_document_types` (`owner_id`);
CREATE INDEX IF NOT EXISTS `depaper_document_types_sort` ON `depaper_document_types` (`name_sort`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_documents_added` ON `depaper_documents` (`added_at`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_documents_correspondent` ON `depaper_documents` (`correspondent_id`);
CREATE INDEX IF NOT EXISTS `depaper_documents_created` ON `depaper_documents` (`created`, `id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_documents_current_file` ON `depaper_documents` (`current_file_id`);
CREATE INDEX IF NOT EXISTS `depaper_documents_deleted` ON `depaper_documents` (`deleted_at`);
CREATE INDEX IF NOT EXISTS `depaper_documents_document_type` ON `depaper_documents` (`document_type_id`);
CREATE INDEX IF NOT EXISTS `depaper_documents_modified` ON `depaper_documents` (`modified_at`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_documents_owner` ON `depaper_documents` (`owner_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_documents_serial_number` ON `depaper_documents` (`archive_serial_number`);
CREATE INDEX IF NOT EXISTS `depaper_documents_storage_path` ON `depaper_documents` (`storage_path_id`);
CREATE INDEX IF NOT EXISTS `depaper_documents_title` ON `depaper_documents` (`title_sort`, `id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_groups_name` ON `depaper_groups` (`name`);
CREATE INDEX IF NOT EXISTS `depaper_history_entries_actor` ON `depaper_history_entries` (`actor_id`);
CREATE INDEX IF NOT EXISTS `depaper_history_entries_document` ON `depaper_history_entries` (`document_id`, `recorded_at`);
CREATE INDEX IF NOT EXISTS `depaper_history_entries_object` ON `depaper_history_entries` (`object_kind`, `object_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_mail_accounts_name` ON `depaper_mail_accounts` (`name`);
CREATE INDEX IF NOT EXISTS `depaper_mail_accounts_owner` ON `depaper_mail_accounts` (`owner_id`);
CREATE INDEX IF NOT EXISTS `depaper_mail_rule_tags_tag` ON `depaper_mail_rule_tags` (`tag_id`);
CREATE INDEX IF NOT EXISTS `depaper_mail_rules_account` ON `depaper_mail_rules` (`account_id`, `position`);
CREATE INDEX IF NOT EXISTS `depaper_mail_rules_correspondent` ON `depaper_mail_rules` (`assign_correspondent_id`);
CREATE INDEX IF NOT EXISTS `depaper_mail_rules_document_type` ON `depaper_mail_rules` (`assign_document_type_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_mail_rules_name` ON `depaper_mail_rules` (`name`, `owner_key`);
CREATE INDEX IF NOT EXISTS `depaper_mail_rules_owner` ON `depaper_mail_rules` (`owner_id`);
CREATE INDEX IF NOT EXISTS `depaper_notes_author` ON `depaper_notes` (`author_id`);
CREATE INDEX IF NOT EXISTS `depaper_notes_document` ON `depaper_notes` (`document_id`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_notes_file` ON `depaper_notes` (`file_id`);
CREATE INDEX IF NOT EXISTS `depaper_object_group_grants_group` ON `depaper_object_group_grants` (`group_id`, `object_kind`, `object_id`);
CREATE INDEX IF NOT EXISTS `depaper_object_user_grants_user` ON `depaper_object_user_grants` (`user_id`, `object_kind`, `object_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_ocr_templates_name` ON `depaper_ocr_templates` (`name`, `owner_key`);
CREATE INDEX IF NOT EXISTS `depaper_ocr_templates_owner` ON `depaper_ocr_templates` (`owner_id`);
CREATE INDEX IF NOT EXISTS `depaper_ocr_templates_sample_document` ON `depaper_ocr_templates` (`sample_document_id`);
CREATE INDEX IF NOT EXISTS `depaper_ocr_templates_sort` ON `depaper_ocr_templates` (`name_sort`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_ocr_zones_custom_field` ON `depaper_ocr_zones` (`custom_field_id`);
CREATE INDEX IF NOT EXISTS `depaper_ocr_zones_template` ON `depaper_ocr_zones` (`template_id`, `position`);
CREATE INDEX IF NOT EXISTS `depaper_processed_mails_mail` ON `depaper_processed_mails` (`rule_id`, `folder`, `uid`);
CREATE INDEX IF NOT EXISTS `depaper_processed_mails_owner` ON `depaper_processed_mails` (`owner_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_saved_views_name` ON `depaper_saved_views` (`name`, `owner_key`, `name_copy`);
CREATE INDEX IF NOT EXISTS `depaper_saved_views_owner` ON `depaper_saved_views` (`owner_id`);
CREATE INDEX IF NOT EXISTS `depaper_saved_views_sort` ON `depaper_saved_views` (`name_sort`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_share_link_bundle_documents_document` ON `depaper_share_link_bundle_documents` (`document_id`);
CREATE INDEX IF NOT EXISTS `depaper_share_link_bundle_documents_file` ON `depaper_share_link_bundle_documents` (`file_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_share_link_bundle_documents_once` ON `depaper_share_link_bundle_documents` (`bundle_id`, `document_id`, `file_key`);
CREATE INDEX IF NOT EXISTS `depaper_share_link_bundles_expires` ON `depaper_share_link_bundles` (`expires_at`);
CREATE INDEX IF NOT EXISTS `depaper_share_link_bundles_owner` ON `depaper_share_link_bundles` (`owner_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_share_link_bundles_slug` ON `depaper_share_link_bundles` (`slug`);
CREATE INDEX IF NOT EXISTS `depaper_share_links_document` ON `depaper_share_links` (`document_id`);
CREATE INDEX IF NOT EXISTS `depaper_share_links_expires` ON `depaper_share_links` (`expires_at`);
CREATE INDEX IF NOT EXISTS `depaper_share_links_file` ON `depaper_share_links` (`file_id`);
CREATE INDEX IF NOT EXISTS `depaper_share_links_owner` ON `depaper_share_links` (`owner_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_share_links_slug` ON `depaper_share_links` (`slug`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_social_accounts_uid` ON `depaper_social_accounts` (`provider`, `provider_uid`);
CREATE INDEX IF NOT EXISTS `depaper_social_accounts_user` ON `depaper_social_accounts` (`user_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_storage_paths_name` ON `depaper_storage_paths` (`name`, `owner_key`);
CREATE INDEX IF NOT EXISTS `depaper_storage_paths_owner` ON `depaper_storage_paths` (`owner_id`);
CREATE INDEX IF NOT EXISTS `depaper_storage_paths_sort` ON `depaper_storage_paths` (`name_sort`, `id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_tags_name` ON `depaper_tags` (`name`, `owner_key`);
CREATE INDEX IF NOT EXISTS `depaper_tags_owner` ON `depaper_tags` (`owner_id`);
CREATE INDEX IF NOT EXISTS `depaper_tags_parent` ON `depaper_tags` (`parent_id`);
CREATE INDEX IF NOT EXISTS `depaper_tags_sort` ON `depaper_tags` (`name_sort`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_tasks_created` ON `depaper_tasks` (`created_at`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_tasks_document` ON `depaper_tasks` (`document_id`);
CREATE INDEX IF NOT EXISTS `depaper_tasks_kind` ON `depaper_tasks` (`kind`, `created_at`);
CREATE INDEX IF NOT EXISTS `depaper_tasks_owner` ON `depaper_tasks` (`owner_id`);
CREATE INDEX IF NOT EXISTS `depaper_tasks_status` ON `depaper_tasks` (`status`, `created_at`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_tasks_task` ON `depaper_tasks` (`task_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_user_email_addresses_confirmed` ON `depaper_user_email_addresses` (`confirmed_email`);
CREATE INDEX IF NOT EXISTS `depaper_user_groups_group` ON `depaper_user_groups` (`group_id`, `user_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_users_username` ON `depaper_users` (`username`);
CREATE INDEX IF NOT EXISTS `depaper_workflow_action_objects_object` ON `depaper_workflow_action_objects` (`object_kind`, `object_id`);
CREATE INDEX IF NOT EXISTS `depaper_workflow_actions_workflow` ON `depaper_workflow_actions` (`workflow_id`, `position`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_workflow_emails_action` ON `depaper_workflow_emails` (`action_id`);
CREATE INDEX IF NOT EXISTS `depaper_workflow_runs_document` ON `depaper_workflow_runs` (`document_id`);
CREATE INDEX IF NOT EXISTS `depaper_workflow_runs_workflow` ON `depaper_workflow_runs` (`workflow_id`, `document_id`, `run_at`);
CREATE INDEX IF NOT EXISTS `depaper_workflow_trigger_objects_object` ON `depaper_workflow_trigger_objects` (`object_kind`, `object_id`);
CREATE INDEX IF NOT EXISTS `depaper_workflow_triggers_workflow` ON `depaper_workflow_triggers` (`workflow_id`, `position`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_workflow_webhooks_action` ON `depaper_workflow_webhooks` (`action_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_workflows_name` ON `depaper_workflows` (`name`);
CREATE INDEX IF NOT EXISTS `depaper_workflows_position` ON `depaper_workflows` (`position`, `id`);
ALTER TABLE `depaper_api_tokens` ADD CONSTRAINT `fk_depaper_api_tokens_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `depaper_users`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_correspondents` ADD CONSTRAINT `fk_depaper_correspondents_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`);
ALTER TABLE `depaper_custom_field_values` ADD CONSTRAINT `fk_depaper_custom_field_values_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_custom_field_values` ADD CONSTRAINT `fk_depaper_custom_field_values_field_id` FOREIGN KEY IF NOT EXISTS (`field_id`) REFERENCES `depaper_custom_fields`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_document_barcodes` ADD CONSTRAINT `fk_depaper_document_barcodes_file_id` FOREIGN KEY IF NOT EXISTS (`file_id`) REFERENCES `depaper_document_files`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_document_files` ADD CONSTRAINT `fk_depaper_document_files_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_document_links` ADD CONSTRAINT `fk_depaper_document_links_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_document_links` ADD CONSTRAINT `fk_depaper_document_links_field_id` FOREIGN KEY IF NOT EXISTS (`field_id`) REFERENCES `depaper_custom_fields`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_document_links` ADD CONSTRAINT `fk_depaper_document_links_linked_document_id` FOREIGN KEY IF NOT EXISTS (`linked_document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_document_tags` ADD CONSTRAINT `fk_depaper_document_tags_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_document_tags` ADD CONSTRAINT `fk_depaper_document_tags_tag_id` FOREIGN KEY IF NOT EXISTS (`tag_id`) REFERENCES `depaper_tags`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_document_texts` ADD CONSTRAINT `fk_depaper_document_texts_file_id` FOREIGN KEY IF NOT EXISTS (`file_id`) REFERENCES `depaper_document_files`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_document_types` ADD CONSTRAINT `fk_depaper_document_types_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`);
ALTER TABLE `depaper_documents` ADD CONSTRAINT `fk_depaper_documents_correspondent_id` FOREIGN KEY IF NOT EXISTS (`correspondent_id`) REFERENCES `depaper_correspondents`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_documents` ADD CONSTRAINT `fk_depaper_documents_document_type_id` FOREIGN KEY IF NOT EXISTS (`document_type_id`) REFERENCES `depaper_document_types`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_documents` ADD CONSTRAINT `fk_depaper_documents_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_documents` ADD CONSTRAINT `fk_depaper_documents_storage_path_id` FOREIGN KEY IF NOT EXISTS (`storage_path_id`) REFERENCES `depaper_storage_paths`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_group_permissions` ADD CONSTRAINT `fk_depaper_group_permissions_group_id` FOREIGN KEY IF NOT EXISTS (`group_id`) REFERENCES `depaper_groups`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_history_entries` ADD CONSTRAINT `fk_depaper_history_entries_actor_id` FOREIGN KEY IF NOT EXISTS (`actor_id`) REFERENCES `depaper_users`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_mail_accounts` ADD CONSTRAINT `fk_depaper_mail_accounts_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_mail_rule_tags` ADD CONSTRAINT `fk_depaper_mail_rule_tags_rule_id` FOREIGN KEY IF NOT EXISTS (`rule_id`) REFERENCES `depaper_mail_rules`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_mail_rule_tags` ADD CONSTRAINT `fk_depaper_mail_rule_tags_tag_id` FOREIGN KEY IF NOT EXISTS (`tag_id`) REFERENCES `depaper_tags`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_mail_rules` ADD CONSTRAINT `fk_depaper_mail_rules_account_id` FOREIGN KEY IF NOT EXISTS (`account_id`) REFERENCES `depaper_mail_accounts`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_mail_rules` ADD CONSTRAINT `fk_depaper_mail_rules_assign_correspondent_id` FOREIGN KEY IF NOT EXISTS (`assign_correspondent_id`) REFERENCES `depaper_correspondents`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_mail_rules` ADD CONSTRAINT `fk_depaper_mail_rules_assign_document_type_id` FOREIGN KEY IF NOT EXISTS (`assign_document_type_id`) REFERENCES `depaper_document_types`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_mail_rules` ADD CONSTRAINT `fk_depaper_mail_rules_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`);
ALTER TABLE `depaper_notes` ADD CONSTRAINT `fk_depaper_notes_author_id` FOREIGN KEY IF NOT EXISTS (`author_id`) REFERENCES `depaper_users`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_notes` ADD CONSTRAINT `fk_depaper_notes_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_notes` ADD CONSTRAINT `fk_depaper_notes_file_id` FOREIGN KEY IF NOT EXISTS (`file_id`) REFERENCES `depaper_document_files`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_object_group_grants` ADD CONSTRAINT `fk_depaper_object_group_grants_group_id` FOREIGN KEY IF NOT EXISTS (`group_id`) REFERENCES `depaper_groups`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_object_user_grants` ADD CONSTRAINT `fk_depaper_object_user_grants_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `depaper_users`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_ocr_templates` ADD CONSTRAINT `fk_depaper_ocr_templates_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`);
ALTER TABLE `depaper_ocr_templates` ADD CONSTRAINT `fk_depaper_ocr_templates_sample_document_id` FOREIGN KEY IF NOT EXISTS (`sample_document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_ocr_zones` ADD CONSTRAINT `fk_depaper_ocr_zones_custom_field_id` FOREIGN KEY IF NOT EXISTS (`custom_field_id`) REFERENCES `depaper_custom_fields`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_ocr_zones` ADD CONSTRAINT `fk_depaper_ocr_zones_template_id` FOREIGN KEY IF NOT EXISTS (`template_id`) REFERENCES `depaper_ocr_templates`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_processed_mails` ADD CONSTRAINT `fk_depaper_processed_mails_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_processed_mails` ADD CONSTRAINT `fk_depaper_processed_mails_rule_id` FOREIGN KEY IF NOT EXISTS (`rule_id`) REFERENCES `depaper_mail_rules`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_saved_view_rules` ADD CONSTRAINT `fk_depaper_saved_view_rules_saved_view_id` FOREIGN KEY IF NOT EXISTS (`saved_view_id`) REFERENCES `depaper_saved_views`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_saved_views` ADD CONSTRAINT `fk_depaper_saved_views_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`);
ALTER TABLE `depaper_second_factors` ADD CONSTRAINT `fk_depaper_second_factors_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `depaper_users`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_share_link_bundle_documents` ADD CONSTRAINT `fk_depaper_share_link_bundle_documents_bundle_id` FOREIGN KEY IF NOT EXISTS (`bundle_id`) REFERENCES `depaper_share_link_bundles`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_share_link_bundle_documents` ADD CONSTRAINT `fk_depaper_share_link_bundle_documents_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_share_link_bundle_documents` ADD CONSTRAINT `fk_depaper_share_link_bundle_documents_file_id` FOREIGN KEY IF NOT EXISTS (`file_id`) REFERENCES `depaper_document_files`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_share_link_bundles` ADD CONSTRAINT `fk_depaper_share_link_bundles_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_share_links` ADD CONSTRAINT `fk_depaper_share_links_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_share_links` ADD CONSTRAINT `fk_depaper_share_links_file_id` FOREIGN KEY IF NOT EXISTS (`file_id`) REFERENCES `depaper_document_files`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_share_links` ADD CONSTRAINT `fk_depaper_share_links_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_social_accounts` ADD CONSTRAINT `fk_depaper_social_accounts_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `depaper_users`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_storage_paths` ADD CONSTRAINT `fk_depaper_storage_paths_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`);
ALTER TABLE `depaper_tags` ADD CONSTRAINT `fk_depaper_tags_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`);
ALTER TABLE `depaper_tags` ADD CONSTRAINT `fk_depaper_tags_parent_id` FOREIGN KEY IF NOT EXISTS (`parent_id`) REFERENCES `depaper_tags`(`id`);
ALTER TABLE `depaper_tasks` ADD CONSTRAINT `fk_depaper_tasks_owner_id` FOREIGN KEY IF NOT EXISTS (`owner_id`) REFERENCES `depaper_users`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_user_email_addresses` ADD CONSTRAINT `fk_depaper_user_email_addresses_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `depaper_users`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_user_groups` ADD CONSTRAINT `fk_depaper_user_groups_group_id` FOREIGN KEY IF NOT EXISTS (`group_id`) REFERENCES `depaper_groups`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_user_groups` ADD CONSTRAINT `fk_depaper_user_groups_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `depaper_users`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_user_permissions` ADD CONSTRAINT `fk_depaper_user_permissions_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `depaper_users`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_user_preferences` ADD CONSTRAINT `fk_depaper_user_preferences_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `depaper_users`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_workflow_action_objects` ADD CONSTRAINT `fk_depaper_workflow_action_objects_action_id` FOREIGN KEY IF NOT EXISTS (`action_id`) REFERENCES `depaper_workflow_actions`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_workflow_actions` ADD CONSTRAINT `fk_depaper_workflow_actions_workflow_id` FOREIGN KEY IF NOT EXISTS (`workflow_id`) REFERENCES `depaper_workflows`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_workflow_emails` ADD CONSTRAINT `fk_depaper_workflow_emails_action_id` FOREIGN KEY IF NOT EXISTS (`action_id`) REFERENCES `depaper_workflow_actions`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_workflow_runs` ADD CONSTRAINT `fk_depaper_workflow_runs_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_workflow_runs` ADD CONSTRAINT `fk_depaper_workflow_runs_workflow_id` FOREIGN KEY IF NOT EXISTS (`workflow_id`) REFERENCES `depaper_workflows`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_workflow_trigger_objects` ADD CONSTRAINT `fk_depaper_workflow_trigger_objects_trigger_id` FOREIGN KEY IF NOT EXISTS (`trigger_id`) REFERENCES `depaper_workflow_triggers`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_workflow_triggers` ADD CONSTRAINT `fk_depaper_workflow_triggers_workflow_id` FOREIGN KEY IF NOT EXISTS (`workflow_id`) REFERENCES `depaper_workflows`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_workflow_webhooks` ADD CONSTRAINT `fk_depaper_workflow_webhooks_action_id` FOREIGN KEY IF NOT EXISTS (`action_id`) REFERENCES `depaper_workflow_actions`(`id`) ON DELETE CASCADE;
