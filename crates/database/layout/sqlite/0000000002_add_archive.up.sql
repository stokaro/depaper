CREATE TABLE "depaper_configuration" (
  "name" TEXT NOT NULL PRIMARY KEY,
  "value" TEXT NOT NULL
);
CREATE TABLE "depaper_custom_fields" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "name_sort" TEXT COLLATE BINARY NOT NULL,
  "name_fold" TEXT NOT NULL,
  "data_type" TEXT NOT NULL,
  "extra_data" TEXT,
  "created_at" BIGINT NOT NULL
);
CREATE TABLE "depaper_groups" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "name_sort" TEXT COLLATE BINARY NOT NULL,
  "name_fold" TEXT NOT NULL
);
CREATE TABLE "depaper_group_permissions" (
  "group_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_group_permissions_group_id" REFERENCES "depaper_groups" ("id") ON DELETE CASCADE,
  "code" TEXT NOT NULL,
  PRIMARY KEY ("group_id", "code")
);
CREATE TABLE "depaper_object_group_grants" (
  "object_kind" TEXT NOT NULL,
  "object_id" BIGINT NOT NULL,
  "group_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_object_group_grants_group_id" REFERENCES "depaper_groups" ("id") ON DELETE CASCADE,
  "can_view" INTEGER NOT NULL,
  "can_change" INTEGER NOT NULL,
  "can_delete" INTEGER NOT NULL,
  PRIMARY KEY ("object_kind", "object_id", "group_id")
);
CREATE TABLE "depaper_users" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "username" TEXT NOT NULL,
  "username_sort" TEXT COLLATE BINARY NOT NULL,
  "username_fold" TEXT NOT NULL,
  "email" TEXT NOT NULL,
  "password_hash" TEXT NOT NULL,
  "first_name" TEXT NOT NULL,
  "last_name" TEXT NOT NULL,
  "is_active" INTEGER NOT NULL,
  "is_staff" INTEGER NOT NULL,
  "is_superuser" INTEGER NOT NULL,
  "is_internal" INTEGER NOT NULL,
  "joined_at" BIGINT NOT NULL,
  "last_login_at" BIGINT
);
CREATE TABLE "depaper_api_tokens" (
  "user_id" INTEGER PRIMARY KEY CONSTRAINT "fk_depaper_api_tokens_user_id" REFERENCES "depaper_users" ("id") ON DELETE CASCADE,
  "token" TEXT NOT NULL,
  "created_at" BIGINT NOT NULL
);
CREATE TABLE "depaper_correspondents" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "name_sort" TEXT COLLATE BINARY NOT NULL,
  "name_fold" TEXT NOT NULL,
  "match_text" TEXT NOT NULL,
  "match_algorithm" INTEGER NOT NULL,
  "match_ignores_case" INTEGER NOT NULL,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_correspondents_owner_id" REFERENCES "depaper_users" ("id"),
  "owner_key" BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
);
CREATE TABLE "depaper_document_types" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "name_sort" TEXT COLLATE BINARY NOT NULL,
  "name_fold" TEXT NOT NULL,
  "match_text" TEXT NOT NULL,
  "match_algorithm" INTEGER NOT NULL,
  "match_ignores_case" INTEGER NOT NULL,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_document_types_owner_id" REFERENCES "depaper_users" ("id"),
  "owner_key" BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
);
CREATE TABLE "depaper_history_entries" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "object_kind" TEXT NOT NULL,
  "object_id" BIGINT NOT NULL,
  "document_id" BIGINT,
  "field_id" BIGINT,
  "action" TEXT NOT NULL,
  "recorded_at" BIGINT NOT NULL,
  "actor_id" BIGINT CONSTRAINT "fk_depaper_history_entries_actor_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL,
  "remote_address" TEXT,
  "changes" TEXT NOT NULL
);
CREATE TABLE "depaper_mail_accounts" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "imap_server" TEXT NOT NULL,
  "imap_port" INTEGER,
  "imap_security" INTEGER NOT NULL,
  "username" TEXT NOT NULL,
  "password" TEXT NOT NULL,
  "is_token" INTEGER NOT NULL,
  "refresh_token" TEXT,
  "token_expires_at" BIGINT,
  "character_set" TEXT NOT NULL,
  "account_type" INTEGER NOT NULL,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_mail_accounts_owner_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL
);
CREATE TABLE "depaper_mail_rules" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "account_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_mail_rules_account_id" REFERENCES "depaper_mail_accounts" ("id") ON DELETE CASCADE,
  "name" TEXT NOT NULL,
  "position" INTEGER NOT NULL,
  "is_enabled" INTEGER NOT NULL,
  "folder" TEXT NOT NULL,
  "filter_from" TEXT,
  "filter_to" TEXT,
  "filter_subject" TEXT,
  "filter_body" TEXT,
  "filter_attachment_filename_include" TEXT,
  "filter_attachment_filename_exclude" TEXT,
  "maximum_age_days" INTEGER NOT NULL,
  "attachment_type" INTEGER NOT NULL,
  "consumption_scope" INTEGER NOT NULL,
  "pdf_layout" INTEGER NOT NULL,
  "action" INTEGER NOT NULL,
  "action_parameter" TEXT,
  "assign_title_from" INTEGER NOT NULL,
  "assign_correspondent_from" INTEGER NOT NULL,
  "assign_correspondent_id" BIGINT CONSTRAINT "fk_depaper_mail_rules_assign_correspondent_id" REFERENCES "depaper_correspondents" ("id") ON DELETE SET NULL,
  "assign_document_type_id" BIGINT CONSTRAINT "fk_depaper_mail_rules_assign_document_type_id" REFERENCES "depaper_document_types" ("id") ON DELETE SET NULL,
  "assign_owner_from_rule" INTEGER NOT NULL,
  "stop_processing" INTEGER NOT NULL,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_mail_rules_owner_id" REFERENCES "depaper_users" ("id"),
  "owner_key" BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
);
CREATE TABLE "depaper_object_user_grants" (
  "object_kind" TEXT NOT NULL,
  "object_id" BIGINT NOT NULL,
  "user_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_object_user_grants_user_id" REFERENCES "depaper_users" ("id") ON DELETE CASCADE,
  "can_view" INTEGER NOT NULL,
  "can_change" INTEGER NOT NULL,
  "can_delete" INTEGER NOT NULL,
  PRIMARY KEY ("object_kind", "object_id", "user_id")
);
CREATE TABLE "depaper_processed_mails" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "rule_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_processed_mails_rule_id" REFERENCES "depaper_mail_rules" ("id") ON DELETE CASCADE,
  "folder" TEXT NOT NULL,
  "uid" TEXT NOT NULL,
  "uid_validity" TEXT,
  "subject" TEXT NOT NULL,
  "received_at" BIGINT NOT NULL,
  "processed_at" BIGINT NOT NULL,
  "status" TEXT NOT NULL,
  "error" TEXT,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_processed_mails_owner_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL
);
CREATE TABLE "depaper_saved_views" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "name_sort" TEXT COLLATE BINARY NOT NULL,
  "name_fold" TEXT NOT NULL,
  "name_copy" INTEGER NOT NULL,
  "icon" TEXT NOT NULL,
  "sort_field" TEXT,
  "sort_reverse" INTEGER NOT NULL,
  "page_size" INTEGER,
  "display_mode" TEXT,
  "display_fields" TEXT,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_saved_views_owner_id" REFERENCES "depaper_users" ("id"),
  "owner_key" BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
);
CREATE TABLE "depaper_saved_view_rules" (
  "saved_view_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_saved_view_rules_saved_view_id" REFERENCES "depaper_saved_views" ("id") ON DELETE CASCADE,
  "position" INTEGER NOT NULL,
  "rule_type" INTEGER NOT NULL,
  "value" TEXT,
  PRIMARY KEY ("saved_view_id", "position")
);
CREATE TABLE "depaper_second_factors" (
  "user_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_second_factors_user_id" REFERENCES "depaper_users" ("id") ON DELETE CASCADE,
  "kind" TEXT NOT NULL,
  "secret" TEXT NOT NULL,
  "last_used_step" BIGINT,
  "created_at" BIGINT NOT NULL,
  "last_used_at" BIGINT,
  PRIMARY KEY ("user_id", "kind")
);
CREATE TABLE "depaper_share_link_bundles" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "slug" TEXT NOT NULL,
  "file_version" TEXT NOT NULL,
  "created_at" BIGINT NOT NULL,
  "expires_at" BIGINT,
  "status" TEXT NOT NULL,
  "size_bytes" BIGINT,
  "last_error" TEXT,
  "file_path" TEXT,
  "built_at" BIGINT,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_share_link_bundles_owner_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL
);
CREATE TABLE "depaper_social_accounts" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "user_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_social_accounts_user_id" REFERENCES "depaper_users" ("id") ON DELETE CASCADE,
  "provider" TEXT NOT NULL,
  "provider_uid" TEXT NOT NULL,
  "details" TEXT NOT NULL,
  "linked_at" BIGINT NOT NULL,
  "last_login_at" BIGINT
);
CREATE TABLE "depaper_storage_paths" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "name_sort" TEXT COLLATE BINARY NOT NULL,
  "name_fold" TEXT NOT NULL,
  "path" TEXT NOT NULL,
  "match_text" TEXT NOT NULL,
  "match_algorithm" INTEGER NOT NULL,
  "match_ignores_case" INTEGER NOT NULL,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_storage_paths_owner_id" REFERENCES "depaper_users" ("id"),
  "owner_key" BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
);
CREATE TABLE "depaper_documents" (
  "id" INTEGER PRIMARY KEY,
  "title" TEXT NOT NULL,
  "title_fold" TEXT NOT NULL,
  "title_sort" TEXT COLLATE BINARY NOT NULL,
  "created" DATE NOT NULL,
  "added_at" BIGINT NOT NULL,
  "modified_at" BIGINT NOT NULL,
  "deleted_at" BIGINT,
  "correspondent_id" BIGINT CONSTRAINT "fk_depaper_documents_correspondent_id" REFERENCES "depaper_correspondents" ("id") ON DELETE SET NULL,
  "document_type_id" BIGINT CONSTRAINT "fk_depaper_documents_document_type_id" REFERENCES "depaper_document_types" ("id") ON DELETE SET NULL,
  "storage_path_id" BIGINT CONSTRAINT "fk_depaper_documents_storage_path_id" REFERENCES "depaper_storage_paths" ("id") ON DELETE SET NULL,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_documents_owner_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL,
  "archive_serial_number" BIGINT,
  "current_file_id" BIGINT NOT NULL,
  "last_version_number" INTEGER NOT NULL
);
CREATE TABLE "depaper_custom_field_values" (
  "document_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_custom_field_values_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "field_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_custom_field_values_field_id" REFERENCES "depaper_custom_fields" ("id") ON DELETE CASCADE,
  "added_at" BIGINT NOT NULL,
  "is_empty" INTEGER NOT NULL,
  "text_value" TEXT,
  "text_fold" TEXT,
  "text_sort" TEXT COLLATE BINARY,
  "number_value" REAL,
  "date_value" DATE,
  "boolean_value" INTEGER,
  PRIMARY KEY ("document_id", "field_id")
);
CREATE TABLE "depaper_document_files" (
  "id" INTEGER PRIMARY KEY,
  "document_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_document_files_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "version_number" INTEGER NOT NULL,
  "version_label" TEXT,
  "added_at" BIGINT NOT NULL,
  "deleted_at" BIGINT,
  "mime_type" TEXT NOT NULL,
  "checksum" TEXT NOT NULL,
  "page_count" INTEGER,
  "original_name" TEXT,
  "original_name_fold" TEXT,
  "original_path" TEXT,
  "archive_path" TEXT,
  "archive_checksum" TEXT
);
CREATE TABLE "depaper_document_barcodes" (
  "file_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_document_barcodes_file_id" REFERENCES "depaper_document_files" ("id") ON DELETE CASCADE,
  "position" INTEGER NOT NULL,
  "page" INTEGER NOT NULL,
  "value" TEXT NOT NULL,
  "format" TEXT NOT NULL,
  PRIMARY KEY ("file_id", "position")
);
CREATE TABLE "depaper_document_links" (
  "document_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_document_links_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "field_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_document_links_field_id" REFERENCES "depaper_custom_fields" ("id") ON DELETE CASCADE,
  "linked_document_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_document_links_linked_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "position" INTEGER NOT NULL,
  PRIMARY KEY ("document_id", "field_id", "linked_document_id")
);
CREATE TABLE "depaper_document_texts" (
  "file_id" INTEGER PRIMARY KEY CONSTRAINT "fk_depaper_document_texts_file_id" REFERENCES "depaper_document_files" ("id") ON DELETE CASCADE,
  "content" TEXT NOT NULL,
  "content_fold" TEXT NOT NULL
);
CREATE TABLE "depaper_notes" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "document_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_notes_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "file_id" BIGINT CONSTRAINT "fk_depaper_notes_file_id" REFERENCES "depaper_document_files" ("id") ON DELETE CASCADE,
  "author_id" BIGINT CONSTRAINT "fk_depaper_notes_author_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL,
  "created_at" BIGINT NOT NULL,
  "format" TEXT NOT NULL,
  "content" TEXT NOT NULL
);
CREATE TABLE "depaper_ocr_templates" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "name_sort" TEXT COLLATE BINARY NOT NULL,
  "match_text" TEXT NOT NULL,
  "match_algorithm" INTEGER NOT NULL,
  "match_ignores_case" INTEGER NOT NULL,
  "source_width" INTEGER NOT NULL,
  "source_height" INTEGER NOT NULL,
  "sample_document_id" BIGINT CONSTRAINT "fk_depaper_ocr_templates_sample_document_id" REFERENCES "depaper_documents" ("id") ON DELETE SET NULL,
  "is_enabled" INTEGER NOT NULL,
  "combine_formats" TEXT NOT NULL,
  "created_at" BIGINT NOT NULL,
  "modified_at" BIGINT NOT NULL,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_ocr_templates_owner_id" REFERENCES "depaper_users" ("id"),
  "owner_key" BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
);
CREATE TABLE "depaper_ocr_zones" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "template_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_ocr_zones_template_id" REFERENCES "depaper_ocr_templates" ("id") ON DELETE CASCADE,
  "name" TEXT NOT NULL,
  "target" TEXT NOT NULL,
  "custom_field_id" BIGINT CONSTRAINT "fk_depaper_ocr_zones_custom_field_id" REFERENCES "depaper_custom_fields" ("id") ON DELETE SET NULL,
  "page" INTEGER,
  "x" INTEGER NOT NULL,
  "y" INTEGER NOT NULL,
  "width" INTEGER NOT NULL,
  "height" INTEGER NOT NULL,
  "source_width" INTEGER,
  "source_height" INTEGER,
  "ocr_language" TEXT NOT NULL,
  "transform" TEXT NOT NULL,
  "date_format" TEXT NOT NULL,
  "validation_regex" TEXT NOT NULL,
  "position" INTEGER NOT NULL
);
CREATE TABLE "depaper_share_link_bundle_documents" (
  "bundle_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_share_link_bundle_documents_bundle_id" REFERENCES "depaper_share_link_bundles" ("id") ON DELETE CASCADE,
  "position" INTEGER NOT NULL,
  "document_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_share_link_bundle_documents_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "file_id" BIGINT CONSTRAINT "fk_depaper_share_link_bundle_documents_file_id" REFERENCES "depaper_document_files" ("id") ON DELETE CASCADE,
  "file_key" BIGINT GENERATED ALWAYS AS (COALESCE(file_id, 0)) STORED,
  PRIMARY KEY ("bundle_id", "position")
);
CREATE TABLE "depaper_share_links" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "document_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_share_links_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "file_id" BIGINT CONSTRAINT "fk_depaper_share_links_file_id" REFERENCES "depaper_document_files" ("id") ON DELETE CASCADE,
  "slug" TEXT NOT NULL,
  "file_version" TEXT NOT NULL,
  "created_at" BIGINT NOT NULL,
  "expires_at" BIGINT,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_share_links_owner_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL
);
CREATE TABLE "depaper_tags" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "name_sort" TEXT COLLATE BINARY NOT NULL,
  "name_fold" TEXT NOT NULL,
  "color" TEXT NOT NULL,
  "is_inbox_tag" INTEGER NOT NULL,
  "parent_id" BIGINT CONSTRAINT "fk_depaper_tags_parent_id" REFERENCES "depaper_tags" ("id"),
  "match_text" TEXT NOT NULL,
  "match_algorithm" INTEGER NOT NULL,
  "match_ignores_case" INTEGER NOT NULL,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_tags_owner_id" REFERENCES "depaper_users" ("id"),
  "owner_key" BIGINT GENERATED ALWAYS AS (COALESCE(owner_id, 0)) STORED
);
CREATE TABLE "depaper_document_tags" (
  "document_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_document_tags_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "tag_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_document_tags_tag_id" REFERENCES "depaper_tags" ("id") ON DELETE CASCADE,
  PRIMARY KEY ("document_id", "tag_id")
);
CREATE TABLE "depaper_mail_rule_tags" (
  "rule_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_mail_rule_tags_rule_id" REFERENCES "depaper_mail_rules" ("id") ON DELETE CASCADE,
  "tag_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_mail_rule_tags_tag_id" REFERENCES "depaper_tags" ("id") ON DELETE CASCADE,
  PRIMARY KEY ("rule_id", "tag_id")
);
CREATE TABLE "depaper_tasks" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "task_id" TEXT NOT NULL,
  "kind" TEXT NOT NULL,
  "trigger_source" TEXT NOT NULL,
  "status" TEXT NOT NULL,
  "created_at" BIGINT NOT NULL,
  "started_at" BIGINT,
  "finished_at" BIGINT,
  "duration_seconds" REAL,
  "wait_seconds" REAL,
  "input" TEXT NOT NULL,
  "result" TEXT,
  "private_input" TEXT,
  "attempt" INTEGER NOT NULL,
  "claimed_by" TEXT,
  "file_name_fold" TEXT,
  "message_fold" TEXT,
  "document_id" BIGINT,
  "duplicate_of_id" BIGINT,
  "is_acknowledged" INTEGER NOT NULL,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_tasks_owner_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL
);
CREATE TABLE "depaper_user_email_addresses" (
  "user_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_user_email_addresses_user_id" REFERENCES "depaper_users" ("id") ON DELETE CASCADE,
  "email" TEXT NOT NULL,
  "is_primary" INTEGER NOT NULL,
  "is_confirmed" INTEGER NOT NULL,
  "confirmed_email" TEXT GENERATED ALWAYS AS (CASE WHEN is_confirmed THEN email END) STORED,
  PRIMARY KEY ("user_id", "email")
);
CREATE TABLE "depaper_user_groups" (
  "user_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_user_groups_user_id" REFERENCES "depaper_users" ("id") ON DELETE CASCADE,
  "group_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_user_groups_group_id" REFERENCES "depaper_groups" ("id") ON DELETE CASCADE,
  PRIMARY KEY ("user_id", "group_id")
);
CREATE TABLE "depaper_user_permissions" (
  "user_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_user_permissions_user_id" REFERENCES "depaper_users" ("id") ON DELETE CASCADE,
  "code" TEXT NOT NULL,
  PRIMARY KEY ("user_id", "code")
);
CREATE TABLE "depaper_user_preferences" (
  "user_id" INTEGER PRIMARY KEY CONSTRAINT "fk_depaper_user_preferences_user_id" REFERENCES "depaper_users" ("id") ON DELETE CASCADE,
  "settings" TEXT NOT NULL
);
CREATE TABLE "depaper_workflows" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "position" INTEGER NOT NULL,
  "is_enabled" INTEGER NOT NULL
);
CREATE TABLE "depaper_workflow_actions" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "workflow_id" BIGINT CONSTRAINT "fk_depaper_workflow_actions_workflow_id" REFERENCES "depaper_workflows" ("id") ON DELETE CASCADE,
  "position" INTEGER NOT NULL,
  "kind" INTEGER NOT NULL,
  "assign_title" TEXT,
  "assign_custom_field_values" TEXT,
  "remove_all_tags" INTEGER NOT NULL,
  "remove_all_correspondents" INTEGER NOT NULL,
  "remove_all_document_types" INTEGER NOT NULL,
  "remove_all_storage_paths" INTEGER NOT NULL,
  "remove_all_custom_fields" INTEGER NOT NULL,
  "remove_all_owners" INTEGER NOT NULL,
  "remove_all_permissions" INTEGER NOT NULL,
  "passwords" TEXT,
  "ai_suggestion_fields" TEXT,
  "ai_create_missing" INTEGER NOT NULL,
  "ai_overwrite_existing" INTEGER NOT NULL
);
CREATE TABLE "depaper_workflow_action_objects" (
  "action_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_workflow_action_objects_action_id" REFERENCES "depaper_workflow_actions" ("id") ON DELETE CASCADE,
  "role" TEXT NOT NULL,
  "object_kind" TEXT NOT NULL,
  "object_id" BIGINT NOT NULL,
  PRIMARY KEY ("action_id", "role", "object_id")
);
CREATE TABLE "depaper_workflow_emails" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "action_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_workflow_emails_action_id" REFERENCES "depaper_workflow_actions" ("id") ON DELETE CASCADE,
  "subject" TEXT NOT NULL,
  "body" TEXT NOT NULL,
  "recipients" TEXT NOT NULL,
  "include_document" INTEGER NOT NULL
);
CREATE TABLE "depaper_workflow_runs" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "workflow_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_workflow_runs_workflow_id" REFERENCES "depaper_workflows" ("id") ON DELETE CASCADE,
  "document_id" BIGINT CONSTRAINT "fk_depaper_workflow_runs_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "trigger_kind" INTEGER,
  "run_at" BIGINT NOT NULL
);
CREATE TABLE "depaper_workflow_triggers" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "workflow_id" BIGINT CONSTRAINT "fk_depaper_workflow_triggers_workflow_id" REFERENCES "depaper_workflows" ("id") ON DELETE CASCADE,
  "position" INTEGER NOT NULL,
  "kind" INTEGER NOT NULL,
  "sources" TEXT NOT NULL,
  "filter_path" TEXT,
  "filter_filename" TEXT,
  "match_text" TEXT NOT NULL,
  "match_algorithm" INTEGER NOT NULL,
  "match_ignores_case" INTEGER NOT NULL,
  "filter_custom_field_query" TEXT,
  "schedule_offset_days" INTEGER NOT NULL,
  "schedule_is_recurring" INTEGER NOT NULL,
  "schedule_interval_days" INTEGER NOT NULL,
  "schedule_date_field" TEXT NOT NULL
);
CREATE TABLE "depaper_workflow_trigger_objects" (
  "trigger_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_workflow_trigger_objects_trigger_id" REFERENCES "depaper_workflow_triggers" ("id") ON DELETE CASCADE,
  "role" TEXT NOT NULL,
  "object_kind" TEXT NOT NULL,
  "object_id" BIGINT NOT NULL,
  PRIMARY KEY ("trigger_id", "role", "object_id")
);
CREATE TABLE "depaper_workflow_webhooks" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "action_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_workflow_webhooks_action_id" REFERENCES "depaper_workflow_actions" ("id") ON DELETE CASCADE,
  "url" TEXT NOT NULL,
  "use_params" INTEGER NOT NULL,
  "as_json" INTEGER NOT NULL,
  "params" TEXT,
  "body" TEXT,
  "headers" TEXT,
  "include_document" INTEGER NOT NULL
);
ALTER TABLE "depaper_installation" ADD COLUMN "takeover" TEXT;
ALTER TABLE "depaper_installation" ADD COLUMN "takeover_attempt" TEXT;
ALTER TABLE "depaper_installation" ADD COLUMN "takeover_started_at" BIGINT;
ALTER TABLE "depaper_installation" ADD COLUMN "takeover_finished_at" BIGINT;
ALTER TABLE "depaper_installation" ADD COLUMN "last_document_id" BIGINT NOT NULL DEFAULT 0;
ALTER TABLE "depaper_installation" ADD COLUMN "takeover_last_document_id" BIGINT;
CREATE UNIQUE INDEX "depaper_api_tokens_token" ON "depaper_api_tokens" ("token");
CREATE UNIQUE INDEX "depaper_correspondents_name" ON "depaper_correspondents" ("name", "owner_key");
CREATE INDEX "depaper_correspondents_owner" ON "depaper_correspondents" ("owner_id");
CREATE INDEX "depaper_correspondents_sort" ON "depaper_correspondents" ("name_sort", "id");
CREATE INDEX "depaper_custom_field_values_date" ON "depaper_custom_field_values" ("field_id", "date_value");
CREATE INDEX "depaper_custom_field_values_number" ON "depaper_custom_field_values" ("field_id", "number_value");
CREATE INDEX "depaper_custom_field_values_text" ON "depaper_custom_field_values" ("field_id", "text_sort");
CREATE UNIQUE INDEX "depaper_custom_fields_name" ON "depaper_custom_fields" ("name");
CREATE INDEX "depaper_custom_fields_sort" ON "depaper_custom_fields" ("name_sort", "id");
CREATE INDEX "depaper_document_files_archive_checksum" ON "depaper_document_files" ("archive_checksum");
CREATE UNIQUE INDEX "depaper_document_files_archive_path" ON "depaper_document_files" ("archive_path");
CREATE INDEX "depaper_document_files_checksum" ON "depaper_document_files" ("checksum");
CREATE INDEX "depaper_document_files_deleted" ON "depaper_document_files" ("deleted_at");
CREATE UNIQUE INDEX "depaper_document_files_original_path" ON "depaper_document_files" ("original_path");
CREATE UNIQUE INDEX "depaper_document_files_version" ON "depaper_document_files" ("document_id", "version_number");
CREATE INDEX "depaper_document_links_field" ON "depaper_document_links" ("field_id");
CREATE INDEX "depaper_document_links_linked_document" ON "depaper_document_links" ("linked_document_id", "field_id");
CREATE INDEX "depaper_document_tags_tag" ON "depaper_document_tags" ("tag_id", "document_id");
CREATE UNIQUE INDEX "depaper_document_types_name" ON "depaper_document_types" ("name", "owner_key");
CREATE INDEX "depaper_document_types_owner" ON "depaper_document_types" ("owner_id");
CREATE INDEX "depaper_document_types_sort" ON "depaper_document_types" ("name_sort", "id");
CREATE INDEX "depaper_documents_added" ON "depaper_documents" ("added_at", "id");
CREATE INDEX "depaper_documents_correspondent" ON "depaper_documents" ("correspondent_id");
CREATE INDEX "depaper_documents_created" ON "depaper_documents" ("created", "id");
CREATE UNIQUE INDEX "depaper_documents_current_file" ON "depaper_documents" ("current_file_id");
CREATE INDEX "depaper_documents_deleted" ON "depaper_documents" ("deleted_at");
CREATE INDEX "depaper_documents_document_type" ON "depaper_documents" ("document_type_id");
CREATE INDEX "depaper_documents_modified" ON "depaper_documents" ("modified_at", "id");
CREATE INDEX "depaper_documents_owner" ON "depaper_documents" ("owner_id");
CREATE UNIQUE INDEX "depaper_documents_serial_number" ON "depaper_documents" ("archive_serial_number");
CREATE INDEX "depaper_documents_storage_path" ON "depaper_documents" ("storage_path_id");
CREATE INDEX "depaper_documents_title" ON "depaper_documents" ("title_sort", "id");
CREATE UNIQUE INDEX "depaper_groups_name" ON "depaper_groups" ("name");
CREATE INDEX "depaper_history_entries_actor" ON "depaper_history_entries" ("actor_id");
CREATE INDEX "depaper_history_entries_document" ON "depaper_history_entries" ("document_id", "recorded_at");
CREATE INDEX "depaper_history_entries_object" ON "depaper_history_entries" ("object_kind", "object_id");
CREATE UNIQUE INDEX "depaper_mail_accounts_name" ON "depaper_mail_accounts" ("name");
CREATE INDEX "depaper_mail_accounts_owner" ON "depaper_mail_accounts" ("owner_id");
CREATE INDEX "depaper_mail_rule_tags_tag" ON "depaper_mail_rule_tags" ("tag_id");
CREATE INDEX "depaper_mail_rules_account" ON "depaper_mail_rules" ("account_id", "position");
CREATE INDEX "depaper_mail_rules_correspondent" ON "depaper_mail_rules" ("assign_correspondent_id");
CREATE INDEX "depaper_mail_rules_document_type" ON "depaper_mail_rules" ("assign_document_type_id");
CREATE UNIQUE INDEX "depaper_mail_rules_name" ON "depaper_mail_rules" ("name", "owner_key");
CREATE INDEX "depaper_mail_rules_owner" ON "depaper_mail_rules" ("owner_id");
CREATE INDEX "depaper_notes_author" ON "depaper_notes" ("author_id");
CREATE INDEX "depaper_notes_document" ON "depaper_notes" ("document_id", "id");
CREATE INDEX "depaper_notes_file" ON "depaper_notes" ("file_id");
CREATE INDEX "depaper_object_group_grants_group" ON "depaper_object_group_grants" ("group_id", "object_kind", "object_id");
CREATE INDEX "depaper_object_user_grants_user" ON "depaper_object_user_grants" ("user_id", "object_kind", "object_id");
CREATE UNIQUE INDEX "depaper_ocr_templates_name" ON "depaper_ocr_templates" ("name", "owner_key");
CREATE INDEX "depaper_ocr_templates_owner" ON "depaper_ocr_templates" ("owner_id");
CREATE INDEX "depaper_ocr_templates_sample_document" ON "depaper_ocr_templates" ("sample_document_id");
CREATE INDEX "depaper_ocr_templates_sort" ON "depaper_ocr_templates" ("name_sort", "id");
CREATE INDEX "depaper_ocr_zones_custom_field" ON "depaper_ocr_zones" ("custom_field_id");
CREATE INDEX "depaper_ocr_zones_template" ON "depaper_ocr_zones" ("template_id", "position");
CREATE INDEX "depaper_processed_mails_mail" ON "depaper_processed_mails" ("rule_id", "folder", "uid");
CREATE INDEX "depaper_processed_mails_owner" ON "depaper_processed_mails" ("owner_id");
CREATE UNIQUE INDEX "depaper_saved_views_name" ON "depaper_saved_views" ("name", "owner_key", "name_copy");
CREATE INDEX "depaper_saved_views_owner" ON "depaper_saved_views" ("owner_id");
CREATE INDEX "depaper_saved_views_sort" ON "depaper_saved_views" ("name_sort", "id");
CREATE INDEX "depaper_share_link_bundle_documents_document" ON "depaper_share_link_bundle_documents" ("document_id");
CREATE INDEX "depaper_share_link_bundle_documents_file" ON "depaper_share_link_bundle_documents" ("file_id");
CREATE UNIQUE INDEX "depaper_share_link_bundle_documents_once" ON "depaper_share_link_bundle_documents" ("bundle_id", "document_id", "file_key");
CREATE INDEX "depaper_share_link_bundles_expires" ON "depaper_share_link_bundles" ("expires_at");
CREATE INDEX "depaper_share_link_bundles_owner" ON "depaper_share_link_bundles" ("owner_id");
CREATE UNIQUE INDEX "depaper_share_link_bundles_slug" ON "depaper_share_link_bundles" ("slug");
CREATE INDEX "depaper_share_links_document" ON "depaper_share_links" ("document_id");
CREATE INDEX "depaper_share_links_expires" ON "depaper_share_links" ("expires_at");
CREATE INDEX "depaper_share_links_file" ON "depaper_share_links" ("file_id");
CREATE INDEX "depaper_share_links_owner" ON "depaper_share_links" ("owner_id");
CREATE UNIQUE INDEX "depaper_share_links_slug" ON "depaper_share_links" ("slug");
CREATE UNIQUE INDEX "depaper_social_accounts_uid" ON "depaper_social_accounts" ("provider", "provider_uid");
CREATE INDEX "depaper_social_accounts_user" ON "depaper_social_accounts" ("user_id");
CREATE UNIQUE INDEX "depaper_storage_paths_name" ON "depaper_storage_paths" ("name", "owner_key");
CREATE INDEX "depaper_storage_paths_owner" ON "depaper_storage_paths" ("owner_id");
CREATE INDEX "depaper_storage_paths_sort" ON "depaper_storage_paths" ("name_sort", "id");
CREATE UNIQUE INDEX "depaper_tags_name" ON "depaper_tags" ("name", "owner_key");
CREATE INDEX "depaper_tags_owner" ON "depaper_tags" ("owner_id");
CREATE INDEX "depaper_tags_parent" ON "depaper_tags" ("parent_id");
CREATE INDEX "depaper_tags_sort" ON "depaper_tags" ("name_sort", "id");
CREATE INDEX "depaper_tasks_created" ON "depaper_tasks" ("created_at", "id");
CREATE INDEX "depaper_tasks_document" ON "depaper_tasks" ("document_id");
CREATE INDEX "depaper_tasks_kind" ON "depaper_tasks" ("kind", "created_at");
CREATE INDEX "depaper_tasks_owner" ON "depaper_tasks" ("owner_id");
CREATE INDEX "depaper_tasks_status" ON "depaper_tasks" ("status", "created_at");
CREATE UNIQUE INDEX "depaper_tasks_task" ON "depaper_tasks" ("task_id");
CREATE UNIQUE INDEX "depaper_user_email_addresses_confirmed" ON "depaper_user_email_addresses" ("confirmed_email");
CREATE INDEX "depaper_user_groups_group" ON "depaper_user_groups" ("group_id", "user_id");
CREATE UNIQUE INDEX "depaper_users_username" ON "depaper_users" ("username");
CREATE INDEX "depaper_workflow_action_objects_object" ON "depaper_workflow_action_objects" ("object_kind", "object_id");
CREATE INDEX "depaper_workflow_actions_workflow" ON "depaper_workflow_actions" ("workflow_id", "position");
CREATE UNIQUE INDEX "depaper_workflow_emails_action" ON "depaper_workflow_emails" ("action_id");
CREATE INDEX "depaper_workflow_runs_document" ON "depaper_workflow_runs" ("document_id");
CREATE INDEX "depaper_workflow_runs_workflow" ON "depaper_workflow_runs" ("workflow_id", "document_id", "run_at");
CREATE INDEX "depaper_workflow_trigger_objects_object" ON "depaper_workflow_trigger_objects" ("object_kind", "object_id");
CREATE INDEX "depaper_workflow_triggers_workflow" ON "depaper_workflow_triggers" ("workflow_id", "position");
CREATE UNIQUE INDEX "depaper_workflow_webhooks_action" ON "depaper_workflow_webhooks" ("action_id");
CREATE UNIQUE INDEX "depaper_workflows_name" ON "depaper_workflows" ("name");
CREATE INDEX "depaper_workflows_position" ON "depaper_workflows" ("position", "id");
