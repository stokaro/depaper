SET foreign_key_checks = 0, sql_mode = 'NO_AUTO_VALUE_ON_ZERO';
CREATE TABLE `account_emailaddress` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `email` varchar(254) NOT NULL,
  `verified` tinyint(1) NOT NULL,
  `primary` tinyint(1) NOT NULL,
  `user_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `account_emailaddress_user_id_email_987c8728_uniq` (`user_id`,`email`),
  KEY `account_emailaddress_email_03be32b2` (`email`),
  CONSTRAINT `account_emailaddress_user_id_2c513194_fk_auth_user_id` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `account_emailaddress` VALUES (1,'kilgore@kilgore.trout',1,1,8);
CREATE TABLE `auditlog_logentry` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `object_pk` varchar(255) NOT NULL,
  `object_id` bigint(20) DEFAULT NULL,
  `object_repr` longtext NOT NULL,
  `action` smallint(5) unsigned NOT NULL CHECK (`action` >= 0),
  `changes` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`changes`)),
  `timestamp` datetime(6) NOT NULL,
  `actor_id` int(11) DEFAULT NULL,
  `content_type_id` int(11) NOT NULL,
  `remote_addr` char(39) DEFAULT NULL,
  `additional_data` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`additional_data`)),
  `serialized_data` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`serialized_data`)),
  `cid` varchar(255) DEFAULT NULL,
  `changes_text` longtext NOT NULL,
  `remote_port` int(10) unsigned DEFAULT NULL CHECK (`remote_port` >= 0),
  `actor_email` varchar(254) DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `auditlog_logentry_actor_id_959271d2_fk_auth_user_id` (`actor_id`),
  KEY `auditlog_logentry_content_type_id_75830218_fk_django_co` (`content_type_id`),
  KEY `auditlog_logentry_object_id_09c2eee8` (`object_id`),
  KEY `auditlog_logentry_object_pk_6e3219c0` (`object_pk`),
  KEY `auditlog_logentry_action_229afe39` (`action`),
  KEY `auditlog_logentry_timestamp_37867bb0` (`timestamp`),
  KEY `auditlog_logentry_cid_9f467263` (`cid`),
  CONSTRAINT `auditlog_logentry_actor_id_959271d2_fk_auth_user_id` FOREIGN KEY (`actor_id`) REFERENCES `auth_user` (`id`),
  CONSTRAINT `auditlog_logentry_content_type_id_75830218_fk_django_co` FOREIGN KEY (`content_type_id`) REFERENCES `django_content_type` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=109 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `auditlog_logentry` VALUES (1,'1',1,'Inbox',0,'{\"tn_children\": [\"None\", \"documents.Tag.None\"], \"owner\": [\"None\", \"2\"], \"name\": [\"None\", \"Inbox\"], \"id\": [\"None\", \"1\"], \"match\": [\"None\", \"\"], \"matching_algorithm\": [\"None\", \"0\"], \"tn_parent\": [\"None\", \"None\"], \"color\": [\"None\", \"#1f78b4\"], \"is_inbox_tag\": [\"None\", \"True\"], \"is_insensitive\": [\"None\", \"True\"]}','2026-12-26 11:02:49.123259',NULL,16,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (2,'2',2,'Bank',0,'{\"tn_children\": [\"None\", \"documents.Tag.None\"], \"owner\": [\"None\", \"None\"], \"name\": [\"None\", \"Bank\"], \"id\": [\"None\", \"2\"], \"match\": [\"None\", \"bank statement\"], \"matching_algorithm\": [\"None\", \"2\"], \"tn_parent\": [\"None\", \"None\"], \"color\": [\"None\", \"#a6cee3\"], \"is_inbox_tag\": [\"None\", \"False\"], \"is_insensitive\": [\"None\", \"True\"]}','2026-12-26 11:02:49.470201',NULL,16,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (3,'3',3,'bank',0,'{\"tn_children\": [\"None\", \"documents.Tag.None\"], \"owner\": [\"None\", \"None\"], \"name\": [\"None\", \"bank\"], \"id\": [\"None\", \"3\"], \"match\": [\"None\", \"\"], \"matching_algorithm\": [\"None\", \"6\"], \"tn_parent\": [\"None\", \"None\"], \"color\": [\"None\", \"#a6cee3\"], \"is_inbox_tag\": [\"None\", \"False\"], \"is_insensitive\": [\"None\", \"True\"]}','2026-12-26 11:02:49.800859',NULL,16,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (4,'4',4,'Konto 😀',0,'{\"tn_children\": [\"None\", \"documents.Tag.None\"], \"owner\": [\"None\", \"2\"], \"name\": [\"None\", \"Konto \\ud83d\\ude00\"], \"id\": [\"None\", \"4\"], \"match\": [\"None\", \"\"], \"matching_algorithm\": [\"None\", \"1\"], \"tn_parent\": [\"None\", \"2\"], \"color\": [\"None\", \"#FF00aa\"], \"is_inbox_tag\": [\"None\", \"False\"], \"is_insensitive\": [\"None\", \"True\"]}','2026-12-26 11:02:50.133952',NULL,16,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (5,'5',5,'Geschlossen',0,'{\"tn_children\": [\"None\", \"documents.Tag.None\"], \"owner\": [\"None\", \"2\"], \"name\": [\"None\", \"Geschlossen\"], \"id\": [\"None\", \"5\"], \"match\": [\"None\", \"\"], \"matching_algorithm\": [\"None\", \"1\"], \"tn_parent\": [\"None\", \"4\"], \"color\": [\"None\", \"#a6cee3\"], \"is_inbox_tag\": [\"None\", \"False\"], \"is_insensitive\": [\"None\", \"True\"]}','2026-12-26 11:02:50.522121',NULL,16,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (6,'6',6,'Bank',0,'{\"tn_children\": [\"None\", \"documents.Tag.None\"], \"owner\": [\"None\", \"3\"], \"name\": [\"None\", \"Bank\"], \"id\": [\"None\", \"6\"], \"match\": [\"None\", \"^a+$\"], \"matching_algorithm\": [\"None\", \"4\"], \"tn_parent\": [\"None\", \"None\"], \"color\": [\"None\", \"#a6cee3\"], \"is_inbox_tag\": [\"None\", \"False\"], \"is_insensitive\": [\"None\", \"False\"]}','2026-12-26 11:02:50.880253',NULL,16,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (7,'1',1,'Äcme & Söhne',0,'{\"documents\": [\"None\", \"documents.Document.None\"], \"is_insensitive\": [\"None\", \"True\"], \"owner\": [\"None\", \"None\"], \"name\": [\"None\", \"\\u00c4cme & S\\u00f6hne\"], \"id\": [\"None\", \"1\"], \"match\": [\"None\", \"acme\"], \"matching_algorithm\": [\"None\", \"1\"]}','2026-12-26 11:02:51.183286',NULL,13,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (8,'2',2,'City Hall',0,'{\"documents\": [\"None\", \"documents.Document.None\"], \"is_insensitive\": [\"None\", \"True\"], \"owner\": [\"None\", \"2\"], \"name\": [\"None\", \"City Hall\"], \"id\": [\"None\", \"2\"], \"match\": [\"None\", \"\"], \"matching_algorithm\": [\"None\", \"1\"]}','2026-12-26 11:02:51.566659',NULL,13,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (9,'1',1,'Invoice',0,'{\"owner\": [\"None\", \"None\"], \"id\": [\"None\", \"1\"], \"name\": [\"None\", \"Invoice\"], \"match\": [\"None\", \"\"], \"matching_algorithm\": [\"None\", \"1\"], \"is_insensitive\": [\"None\", \"True\"], \"documents\": [\"None\", \"documents.Document.None\"]}','2026-12-26 11:02:51.933742',NULL,14,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (10,'2',2,'Letter',0,'{\"owner\": [\"None\", \"3\"], \"id\": [\"None\", \"2\"], \"name\": [\"None\", \"Letter\"], \"match\": [\"None\", \"\"], \"matching_algorithm\": [\"None\", \"1\"], \"is_insensitive\": [\"None\", \"True\"], \"documents\": [\"None\", \"documents.Document.None\"]}','2026-12-26 11:02:52.251788',NULL,14,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (11,'1',1,'A string : string',0,'{\"id\": [\"None\", \"1\"], \"created\": [\"None\", \"2026-12-26 11:02:53.518463\"], \"name\": [\"None\", \"A string\"], \"data_type\": [\"None\", \"string\"], \"fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"extra_data\": [\"None\", \"null\"], \"ocr_zones\": [\"None\", \"documents.OcrTemplateZone.None\"]}','2026-12-26 11:02:53.527296',NULL,19,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (12,'2',2,'A longtext : longtext',0,'{\"id\": [\"None\", \"2\"], \"created\": [\"None\", \"2026-12-26 11:02:53.854533\"], \"name\": [\"None\", \"A longtext\"], \"data_type\": [\"None\", \"longtext\"], \"fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"extra_data\": [\"None\", \"null\"], \"ocr_zones\": [\"None\", \"documents.OcrTemplateZone.None\"]}','2026-12-26 11:02:53.858054',NULL,19,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (13,'3',3,'A url : url',0,'{\"id\": [\"None\", \"3\"], \"created\": [\"None\", \"2026-12-26 11:02:54.179525\"], \"name\": [\"None\", \"A url\"], \"data_type\": [\"None\", \"url\"], \"fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"extra_data\": [\"None\", \"null\"], \"ocr_zones\": [\"None\", \"documents.OcrTemplateZone.None\"]}','2026-12-26 11:02:54.184088',NULL,19,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (14,'4',4,'A date : date',0,'{\"id\": [\"None\", \"4\"], \"created\": [\"None\", \"2026-12-26 11:02:54.498257\"], \"name\": [\"None\", \"A date\"], \"data_type\": [\"None\", \"date\"], \"fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"extra_data\": [\"None\", \"null\"], \"ocr_zones\": [\"None\", \"documents.OcrTemplateZone.None\"]}','2026-12-26 11:02:54.545839',NULL,19,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (15,'5',5,'A boolean : boolean',0,'{\"id\": [\"None\", \"5\"], \"created\": [\"None\", \"2026-12-26 11:02:54.881133\"], \"name\": [\"None\", \"A boolean\"], \"data_type\": [\"None\", \"boolean\"], \"fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"extra_data\": [\"None\", \"null\"], \"ocr_zones\": [\"None\", \"documents.OcrTemplateZone.None\"]}','2026-12-26 11:02:54.896907',NULL,19,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (16,'6',6,'A integer : integer',0,'{\"id\": [\"None\", \"6\"], \"created\": [\"None\", \"2026-12-26 11:02:55.212376\"], \"name\": [\"None\", \"A integer\"], \"data_type\": [\"None\", \"integer\"], \"fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"extra_data\": [\"None\", \"null\"], \"ocr_zones\": [\"None\", \"documents.OcrTemplateZone.None\"]}','2026-12-26 11:02:55.219790',NULL,19,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (17,'7',7,'A float : float',0,'{\"id\": [\"None\", \"7\"], \"created\": [\"None\", \"2026-12-26 11:02:55.597142\"], \"name\": [\"None\", \"A float\"], \"data_type\": [\"None\", \"float\"], \"fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"extra_data\": [\"None\", \"null\"], \"ocr_zones\": [\"None\", \"documents.OcrTemplateZone.None\"]}','2026-12-26 11:02:55.604814',NULL,19,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (18,'8',8,'A documentlink : documentlink',0,'{\"id\": [\"None\", \"8\"], \"created\": [\"None\", \"2026-12-26 11:02:55.914075\"], \"name\": [\"None\", \"A documentlink\"], \"data_type\": [\"None\", \"documentlink\"], \"fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"extra_data\": [\"None\", \"null\"], \"ocr_zones\": [\"None\", \"documents.OcrTemplateZone.None\"]}','2026-12-26 11:02:55.918778',NULL,19,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (19,'9',9,'Amount : monetary',0,'{\"id\": [\"None\", \"9\"], \"created\": [\"None\", \"2026-12-26 11:02:56.250017\"], \"name\": [\"None\", \"Amount\"], \"data_type\": [\"None\", \"monetary\"], \"fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"extra_data\": [\"None\", \"{\\\"default_currency\\\": \\\"EUR\\\"}\"], \"ocr_zones\": [\"None\", \"documents.OcrTemplateZone.None\"]}','2026-12-26 11:02:57.882815',NULL,19,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (20,'10',10,'State : select',0,'{\"id\": [\"None\", \"10\"], \"created\": [\"None\", \"2026-12-26 11:02:58.816190\"], \"name\": [\"None\", \"State\"], \"data_type\": [\"None\", \"select\"], \"fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"extra_data\": [\"None\", \"{\\\"select_options\\\": [{\\\"id\\\": \\\"aaaaaaaaaaaaaaaa\\\", \\\"label\\\": \\\"Paid\\\"}, {\\\"id\\\": \\\"sJa5lVQWOeyD4dbf\\\", \\\"label\\\": \\\"\\\\u00d6pen\\\"}]}\"], \"ocr_zones\": [\"None\", \"documents.OcrTemplateZone.None\"]}','2026-12-26 11:02:58.820518',NULL,19,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (21,'1',1,'2024-03-31 Kontoauszug März',0,'{\"document_type\": [\"None\", \"None\"], \"content\": [\"None\", \"Bank statement of the year\\nSecond page\"], \"mime_type\": [\"None\", \"application/pdf\"], \"checksum\": [\"None\", \"78fbed168b2d7c21e36d981908e71d075dad92eb29c0e56907b9aceb43cb925d\"], \"page_count\": [\"None\", \"2\"], \"created\": [\"None\", \"2024-03-31\"], \"added\": [\"None\", \"2026-12-26 11:03:39.259635\"], \"original_filename\": [\"None\", \"Kontoauszug M\\u00e4rz.pdf\"], \"root_document\": [\"None\", \"None\"], \"custom_fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"share_links\": [\"None\", \"documents.ShareLink.None\"], \"versions\": [\"None\", \"documents.Document.None\"], \"notes\": [\"None\", \"documents.Note.None\"], \"barcodes\": [\"None\", \"documents.DocumentBarcode.None\"], \"workflow_runs\": [\"None\", \"documents.WorkflowRun.None\"], \"id\": [\"None\", \"1\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"owner\": [\"None\", \"None\"], \"correspondent\": [\"None\", \"None\"], \"storage_path\": [\"None\", \"None\"], \"title\": [\"None\", \"Kontoauszug M\\u00e4rz\"]}','2026-12-26 11:03:39.275137',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (22,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Bank\"]}}','2026-12-26 11:03:39.291655',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (23,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Konto \\ud83d\\ude00\"]}}','2026-12-26 11:03:39.300297',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (24,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März',1,'{\"document_type\": [\"None\", \"1\"], \"archive_serial_number\": [\"None\", \"41\"], \"owner\": [\"None\", \"2\"], \"correspondent\": [\"None\", \"1\"]}','2026-12-26 11:03:39.953219',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (25,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Inbox\"]}}','2026-12-26 11:03:40.010902',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (26,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März',1,'{\"archive_checksum\": [\"None\", \"5a133dd5ee8ee8ee1160985f6000efff61dccc0bcd161010abaeb171dd79acb2\"], \"filename\": [\"None\", \"2024/Kontoauszug M\\u00e4rz.pdf\"], \"archive_filename\": [\"None\", \"2024/Kontoauszug M\\u00e4rz.pdf\"]}','2026-12-26 11:03:40.554955',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (27,'2',2,'2023-05-05 Picture',0,'{\"document_type\": [\"None\", \"None\"], \"content\": [\"None\", \"\"], \"mime_type\": [\"None\", \"image/png\"], \"checksum\": [\"None\", \"939f93fde078fd9aaa639d1fd2778dc7fedd2cc72200e92812d514720b610b41\"], \"created\": [\"None\", \"2023-05-05\"], \"added\": [\"None\", \"2026-12-26 11:03:57.608576\"], \"original_filename\": [\"None\", \"photo.png\"], \"root_document\": [\"None\", \"None\"], \"custom_fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"share_links\": [\"None\", \"documents.ShareLink.None\"], \"versions\": [\"None\", \"documents.Document.None\"], \"notes\": [\"None\", \"documents.Note.None\"], \"barcodes\": [\"None\", \"documents.DocumentBarcode.None\"], \"workflow_runs\": [\"None\", \"documents.WorkflowRun.None\"], \"id\": [\"None\", \"2\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"owner\": [\"None\", \"None\"], \"correspondent\": [\"None\", \"None\"], \"storage_path\": [\"None\", \"None\"], \"title\": [\"None\", \"Picture\"]}','2026-12-26 11:03:57.616649',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (28,'2',2,'2023-05-05 Picture',1,'{\"owner\": [\"None\", \"2\"], \"storage_path\": [\"None\", \"1\"]}','2026-12-26 11:03:57.640234',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (29,'2',2,'2023-05-05 Picture',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Inbox\"]}}','2026-12-26 11:03:57.671115',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (30,'2',2,'2023-05-05 Picture',1,'{\"archive_checksum\": [\"None\", \"1164a7108aeb81aa1019711b920a31a86494a66bea9320ea682529e90b2f5530\"], \"filename\": [\"None\", \"archive/none/Picture.png\"], \"archive_filename\": [\"None\", \"archive/none/Picture.pdf\"]}','2026-12-26 11:03:58.248079',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (31,'3',3,'1999-12-31 A text',0,'{\"document_type\": [\"None\", \"None\"], \"content\": [\"None\", \"Gr\\u00f6\\u00dfe: 5 m\\u00b2\\n\"], \"mime_type\": [\"None\", \"text/plain\"], \"checksum\": [\"None\", \"6494bfb73b5d8f1ea938e72b0177d753571455e815133b0cced5ef1edf58dc63\"], \"created\": [\"None\", \"1999-12-31\"], \"added\": [\"None\", \"2026-12-26 11:04:00.145914\"], \"original_filename\": [\"None\", \"note.txt\"], \"root_document\": [\"None\", \"None\"], \"custom_fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"share_links\": [\"None\", \"documents.ShareLink.None\"], \"versions\": [\"None\", \"documents.Document.None\"], \"notes\": [\"None\", \"documents.Note.None\"], \"barcodes\": [\"None\", \"documents.DocumentBarcode.None\"], \"workflow_runs\": [\"None\", \"documents.WorkflowRun.None\"], \"id\": [\"None\", \"3\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"owner\": [\"None\", \"None\"], \"correspondent\": [\"None\", \"None\"], \"storage_path\": [\"None\", \"None\"], \"title\": [\"None\", \"A text\"]}','2026-12-26 11:04:00.152858',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (32,'3',3,'1999-12-31 A text',1,'{\"owner\": [\"None\", \"3\"]}','2026-12-26 11:04:00.162538',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (33,'3',3,'1999-12-31 A text',1,'{\"filename\": [\"None\", \"1999/A text.txt\"]}','2026-12-26 11:04:00.680547',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (34,'4',4,'2024-04-30 Kontoauszug März',0,'{\"document_type\": [\"None\", \"None\"], \"content\": [\"None\", \"Bank statement of the year\\nSecond page\"], \"mime_type\": [\"None\", \"application/pdf\"], \"checksum\": [\"None\", \"78fbed168b2d7c21e36d981908e71d075dad92eb29c0e56907b9aceb43cb925d\"], \"page_count\": [\"None\", \"2\"], \"created\": [\"None\", \"2024-04-30\"], \"added\": [\"None\", \"2026-12-26 11:04:19.947678\"], \"original_filename\": [\"None\", \"copy.pdf\"], \"root_document\": [\"None\", \"None\"], \"custom_fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"share_links\": [\"None\", \"documents.ShareLink.None\"], \"versions\": [\"None\", \"documents.Document.None\"], \"notes\": [\"None\", \"documents.Note.None\"], \"barcodes\": [\"None\", \"documents.DocumentBarcode.None\"], \"workflow_runs\": [\"None\", \"documents.WorkflowRun.None\"], \"id\": [\"None\", \"4\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"owner\": [\"None\", \"None\"], \"correspondent\": [\"None\", \"None\"], \"storage_path\": [\"None\", \"None\"], \"title\": [\"None\", \"Kontoauszug M\\u00e4rz\"]}','2026-12-26 11:04:19.958122',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (35,'4',4,'2024-04-30 Kontoauszug März',1,'{\"owner\": [\"None\", \"2\"]}','2026-12-26 11:04:19.974991',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (36,'4',4,'2024-04-30 Kontoauszug März',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Inbox\"]}}','2026-12-26 11:04:20.035985',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (37,'4',4,'2024-04-30 Kontoauszug März',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Bank\"]}}','2026-12-26 11:04:20.055156',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (38,'4',4,'2024-04-30 Kontoauszug März',1,'{\"archive_checksum\": [\"None\", \"3a850862711de872fbee820efc8eae645d4b1ab49e869c2ccfe8256f48ee49c8\"], \"filename\": [\"None\", \"2024/Kontoauszug M\\u00e4rz_01.pdf\"], \"archive_filename\": [\"None\", \"2024/Kontoauszug M\\u00e4rz_01.pdf\"]}','2026-12-26 11:04:20.503293',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (39,'5',5,'2026-12-26T11:04:21+00:00 Letter',0,'{\"document_type\": [\"None\", \"None\"], \"content\": [\"None\", \"workflow\"], \"mime_type\": [\"None\", \"text/plain\"], \"checksum\": [\"None\", \"da7f739f627198465eeab537a6f7a435dc4a0c332f9e4a8462293eb3f4ab7ee0\"], \"created\": [\"None\", \"2026-12-26 11:04:21+00:00\"], \"added\": [\"None\", \"2026-12-26 11:04:25.145582\"], \"original_filename\": [\"None\", \"for the workflow.txt\"], \"root_document\": [\"None\", \"None\"], \"custom_fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"share_links\": [\"None\", \"documents.ShareLink.None\"], \"versions\": [\"None\", \"documents.Document.None\"], \"notes\": [\"None\", \"documents.Note.None\"], \"barcodes\": [\"None\", \"documents.DocumentBarcode.None\"], \"workflow_runs\": [\"None\", \"documents.WorkflowRun.None\"], \"id\": [\"None\", \"5\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"owner\": [\"None\", \"None\"], \"correspondent\": [\"None\", \"None\"], \"storage_path\": [\"None\", \"None\"], \"title\": [\"None\", \"Letter\"]}','2026-12-26 11:04:25.152714',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (40,'5',5,'2026-12-26T11:04:21+00:00 Letter',1,'{\"created\": [\"2026-12-26\", \"2026-12-26 11:04:21+00:00\"], \"owner\": [\"None\", \"2\"]}','2026-12-26 11:04:25.180411',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (41,'5',5,'2026-12-26 Letter',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Inbox\"]}}','2026-12-26 11:04:25.205562',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (42,'5',5,'2026-12-26 Letter',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Bank\"]}}','2026-12-26 11:04:25.342246',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (43,'1',1,'A string : by workflow',0,'{\"id\": [\"None\", \"1\"], \"created\": [\"None\", \"2026-12-26 11:04:25.383610\"], \"document\": [\"None\", \"5\"], \"field\": [\"None\", \"1\"], \"value_text\": [\"None\", \"by workflow\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:25.395688',NULL,20,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (44,'2',2,'A integer : 7',0,'{\"id\": [\"None\", \"2\"], \"created\": [\"None\", \"2026-12-26 11:04:25.400171\"], \"document\": [\"None\", \"5\"], \"field\": [\"None\", \"6\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_int\": [\"None\", \"7\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:25.402190',NULL,20,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (45,'5',5,'2026-12-26 Letter',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"delete\", \"objects\": [\"Inbox\"]}}','2026-12-26 11:04:25.476855',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (46,'5',5,'2026-12-26 Äcme & Söhne  by workflow',1,'{\"document_type\": [\"None\", \"1\"], \"owner\": [\"2\", \"3\"], \"correspondent\": [\"None\", \"1\"], \"storage_path\": [\"None\", \"1\"], \"title\": [\"Letter\", \" by workflow\"]}','2026-12-26 11:04:25.507763',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (47,'5',5,'2026-12-26 Äcme & Söhne  by workflow',1,'{\"filename\": [\"None\", \"archive/\\u00c4cme & S\\u00f6hne/by workflow.txt\"]}','2026-12-26 11:04:25.865899',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (48,'6',6,'2026-12-26T11:04:26+00:00 In the trash',0,'{\"document_type\": [\"None\", \"None\"], \"content\": [\"None\", \"in the trash\"], \"mime_type\": [\"None\", \"text/plain\"], \"checksum\": [\"None\", \"ceabf4582935c3aaeb3e18e83a38d75bcee75db96d3d8f5dd4bc3cf24b618bd7\"], \"created\": [\"None\", \"2026-12-26 11:04:26+00:00\"], \"added\": [\"None\", \"2026-12-26 11:04:30.529510\"], \"original_filename\": [\"None\", \"trash.txt\"], \"root_document\": [\"None\", \"None\"], \"custom_fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"share_links\": [\"None\", \"documents.ShareLink.None\"], \"versions\": [\"None\", \"documents.Document.None\"], \"notes\": [\"None\", \"documents.Note.None\"], \"barcodes\": [\"None\", \"documents.DocumentBarcode.None\"], \"workflow_runs\": [\"None\", \"documents.WorkflowRun.None\"], \"id\": [\"None\", \"6\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"owner\": [\"None\", \"None\"], \"correspondent\": [\"None\", \"None\"], \"storage_path\": [\"None\", \"None\"], \"title\": [\"None\", \"In the trash\"]}','2026-12-26 11:04:30.539299',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (49,'6',6,'2026-12-26T11:04:26+00:00 In the trash',1,'{\"created\": [\"2026-12-26\", \"2026-12-26 11:04:26+00:00\"], \"archive_serial_number\": [\"None\", \"77\"], \"owner\": [\"None\", \"2\"]}','2026-12-26 11:04:30.552881',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (50,'6',6,'2026-12-26 In the trash',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Inbox\"]}}','2026-12-26 11:04:30.582977',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (51,'6',6,'2026-12-26 In the trash',1,'{\"filename\": [\"None\", \"2026/In the trash.txt\"]}','2026-12-26 11:04:30.934361',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (56,'3',3,'A string : Text ü',0,'{\"id\": [\"None\", \"3\"], \"created\": [\"None\", \"2026-12-26 11:04:41.072188\"], \"document\": [\"None\", \"1\"], \"field\": [\"None\", \"1\"], \"value_text\": [\"None\", \"Text \\u00fc\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:41.075122',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (57,'4',4,'A longtext : Line 1\nLine 2',0,'{\"id\": [\"None\", \"4\"], \"created\": [\"None\", \"2026-12-26 11:04:41.088689\"], \"document\": [\"None\", \"1\"], \"field\": [\"None\", \"2\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"], \"value_long_text\": [\"None\", \"Line 1\\nLine 2\"]}','2026-12-26 11:04:41.090070',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (58,'5',5,'A url : https://example.test/a?b=c',0,'{\"id\": [\"None\", \"5\"], \"created\": [\"None\", \"2026-12-26 11:04:41.108307\"], \"document\": [\"None\", \"1\"], \"field\": [\"None\", \"3\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_url\": [\"None\", \"https://example.test/a?b=c\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:41.122930',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (59,'6',6,'A date : 2024-02-29',0,'{\"id\": [\"None\", \"6\"], \"created\": [\"None\", \"2026-12-26 11:04:41.146042\"], \"document\": [\"None\", \"1\"], \"field\": [\"None\", \"4\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_date\": [\"None\", \"2024-02-29\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:41.148362',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (60,'7',7,'A boolean : False',0,'{\"id\": [\"None\", \"7\"], \"created\": [\"None\", \"2026-12-26 11:04:41.165301\"], \"document\": [\"None\", \"1\"], \"field\": [\"None\", \"5\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_bool\": [\"None\", \"False\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:41.167545',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (61,'8',8,'A integer : -5',0,'{\"id\": [\"None\", \"8\"], \"created\": [\"None\", \"2026-12-26 11:04:41.180752\"], \"document\": [\"None\", \"1\"], \"field\": [\"None\", \"6\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_int\": [\"None\", \"-5\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:41.183356',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (62,'9',9,'A float : 1.5',0,'{\"id\": [\"None\", \"9\"], \"created\": [\"None\", \"2026-12-26 11:04:41.201195\"], \"document\": [\"None\", \"1\"], \"field\": [\"None\", \"7\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_float\": [\"None\", \"1.5\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:41.203366',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (63,'12',12,'A documentlink : [2, 3]',0,'{\"id\": [\"None\", \"12\"], \"created\": [\"None\", \"2026-12-26 11:04:41.234728\"], \"document\": [\"None\", \"1\"], \"field\": [\"None\", \"8\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"[2, 3]\"]}','2026-12-26 11:04:41.236189',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (64,'13',13,'Amount : USD-12.50',0,'{\"id\": [\"None\", \"13\"], \"created\": [\"None\", \"2026-12-26 11:04:41.250213\"], \"document\": [\"None\", \"1\"], \"field\": [\"None\", \"9\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_monetary\": [\"None\", \"USD-12.50\"], \"value_monetary_amount\": [\"None\", \"-12.50\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:41.253559',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (65,'14',14,'State : Öpen',0,'{\"id\": [\"None\", \"14\"], \"created\": [\"None\", \"2026-12-26 11:04:41.268559\"], \"document\": [\"None\", \"1\"], \"field\": [\"None\", \"10\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"], \"value_select\": [\"None\", \"sJa5lVQWOeyD4dbf\"]}','2026-12-26 11:04:41.269875',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (66,'15',15,'A string : None',0,'{\"id\": [\"None\", \"15\"], \"created\": [\"None\", \"2026-12-26 11:04:42.171511\"], \"document\": [\"None\", \"4\"], \"field\": [\"None\", \"1\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:42.173661',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (67,'16',16,'A longtext : None',0,'{\"id\": [\"None\", \"16\"], \"created\": [\"None\", \"2026-12-26 11:04:42.182660\"], \"document\": [\"None\", \"4\"], \"field\": [\"None\", \"2\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:42.184137',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (68,'17',17,'A url : None',0,'{\"id\": [\"None\", \"17\"], \"created\": [\"None\", \"2026-12-26 11:04:42.194782\"], \"document\": [\"None\", \"4\"], \"field\": [\"None\", \"3\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:42.196225',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (69,'18',18,'A date : None',0,'{\"id\": [\"None\", \"18\"], \"created\": [\"None\", \"2026-12-26 11:04:42.205270\"], \"document\": [\"None\", \"4\"], \"field\": [\"None\", \"4\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:42.207336',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (70,'19',19,'A boolean : None',0,'{\"id\": [\"None\", \"19\"], \"created\": [\"None\", \"2026-12-26 11:04:42.216916\"], \"document\": [\"None\", \"4\"], \"field\": [\"None\", \"5\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:42.218306',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (71,'20',20,'A integer : None',0,'{\"id\": [\"None\", \"20\"], \"created\": [\"None\", \"2026-12-26 11:04:42.226397\"], \"document\": [\"None\", \"4\"], \"field\": [\"None\", \"6\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:42.228358',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (72,'21',21,'A float : None',0,'{\"id\": [\"None\", \"21\"], \"created\": [\"None\", \"2026-12-26 11:04:42.239397\"], \"document\": [\"None\", \"4\"], \"field\": [\"None\", \"7\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:42.241685',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (73,'22',22,'Amount : None',0,'{\"id\": [\"None\", \"22\"], \"created\": [\"None\", \"2026-12-26 11:04:42.257846\"], \"document\": [\"None\", \"4\"], \"field\": [\"None\", \"9\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:42.260178',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (74,'23',23,'State : None',0,'{\"id\": [\"None\", \"23\"], \"created\": [\"None\", \"2026-12-26 11:04:42.270775\"], \"document\": [\"None\", \"4\"], \"field\": [\"None\", \"10\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"value_document_ids\": [\"None\", \"null\"]}','2026-12-26 11:04:42.272439',2,20,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (75,'2',2,'2023-05-05 Picture',1,'{\"owner\": [\"2\", \"3\"]}','2026-12-26 11:04:43.214234',2,17,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (76,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März 2024',1,'{\"document_type\": [\"1\", \"2\"], \"title\": [\"Kontoauszug M\\u00e4rz\", \"Kontoauszug M\\u00e4rz 2024\"]}','2026-12-26 11:04:44.744416',2,17,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (77,'8',8,'2024-03-31 Kontoauszug März 2024',0,'{\"document_type\": [\"None\", \"None\"], \"content\": [\"None\", \"Version 1 of the text\"], \"mime_type\": [\"None\", \"application/pdf\"], \"checksum\": [\"None\", \"9f1750fc65f4a6a8cf12af676b04e365504a7519f07bab027f3b989a02af5d52\"], \"page_count\": [\"None\", \"1\"], \"created\": [\"None\", \"2024-03-31\"], \"added\": [\"None\", \"2026-12-26 11:04:58.253536\"], \"original_filename\": [\"None\", \"v1.pdf\"], \"root_document\": [\"None\", \"1\"], \"version_index\": [\"None\", \"1\"], \"version_label\": [\"None\", \"Version 1\"], \"custom_fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"share_links\": [\"None\", \"documents.ShareLink.None\"], \"versions\": [\"None\", \"documents.Document.None\"], \"notes\": [\"None\", \"documents.Note.None\"], \"barcodes\": [\"None\", \"documents.DocumentBarcode.None\"], \"workflow_runs\": [\"None\", \"documents.WorkflowRun.None\"], \"id\": [\"None\", \"8\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"owner\": [\"None\", \"2\"], \"correspondent\": [\"None\", \"None\"], \"storage_path\": [\"None\", \"None\"], \"title\": [\"None\", \"Kontoauszug M\\u00e4rz 2024\"]}','2026-12-26 11:04:58.267366',2,17,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (78,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März 2024',1,'{\"Version Added\": [\"None\", 8]}','2026-12-26 11:04:58.284613',2,17,NULL,'{\"reason\": \"Version added\", \"version_id\": 8}',NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (79,'8',8,'2024-03-31 Kontoauszug März 2024',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Inbox\"]}}','2026-12-26 11:04:58.320564',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (80,'8',8,'2024-03-31 Kontoauszug März 2024',1,'{\"archive_checksum\": [\"None\", \"9eee42da77e40cbc6d40bca249882a1ee2e0357536e47b04925859d1c26f31ce\"], \"filename\": [\"None\", \"2024/Kontoauszug M\\u00e4rz 2024_v2.pdf\"], \"archive_filename\": [\"None\", \"2024/Kontoauszug M\\u00e4rz 2024_v2.pdf\"]}','2026-12-26 11:04:58.757881',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (81,'9',9,'2024-03-31 Kontoauszug März 2024',0,'{\"document_type\": [\"None\", \"None\"], \"content\": [\"None\", \"Version 2 of the text\\nVersion 2 of the text\"], \"mime_type\": [\"None\", \"application/pdf\"], \"checksum\": [\"None\", \"4b2bac5fe01dcebb3e1468fd6de6cb347474d21b7a517556dbeff1a049e2945f\"], \"page_count\": [\"None\", \"2\"], \"created\": [\"None\", \"2024-03-31\"], \"added\": [\"None\", \"2026-12-26 11:05:14.024474\"], \"original_filename\": [\"None\", \"v2.pdf\"], \"root_document\": [\"None\", \"1\"], \"version_index\": [\"None\", \"2\"], \"version_label\": [\"None\", \"Version 2\"], \"custom_fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"share_links\": [\"None\", \"documents.ShareLink.None\"], \"versions\": [\"None\", \"documents.Document.None\"], \"notes\": [\"None\", \"documents.Note.None\"], \"barcodes\": [\"None\", \"documents.DocumentBarcode.None\"], \"workflow_runs\": [\"None\", \"documents.WorkflowRun.None\"], \"id\": [\"None\", \"9\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"owner\": [\"None\", \"2\"], \"correspondent\": [\"None\", \"None\"], \"storage_path\": [\"None\", \"None\"], \"title\": [\"None\", \"Kontoauszug M\\u00e4rz 2024\"]}','2026-12-26 11:05:14.036486',2,17,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (82,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März 2024',1,'{\"Version Added\": [\"None\", 9]}','2026-12-26 11:05:14.052073',2,17,NULL,'{\"reason\": \"Version added\", \"version_id\": 9}',NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (83,'9',9,'2024-03-31 Kontoauszug März 2024',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Inbox\"]}}','2026-12-26 11:05:14.078142',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (84,'9',9,'2024-03-31 Kontoauszug März 2024',1,'{\"archive_checksum\": [\"None\", \"7b0f84e3cf7063c78ad8805562622139f790668fb728ad31abbcb09ca28c60bd\"], \"filename\": [\"None\", \"2024/Kontoauszug M\\u00e4rz 2024_v3.pdf\"], \"archive_filename\": [\"None\", \"2024/Kontoauszug M\\u00e4rz 2024_v3.pdf\"]}','2026-12-26 11:05:14.206181',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (85,'10',10,'2024-03-31 Kontoauszug März 2024',0,'{\"document_type\": [\"None\", \"None\"], \"content\": [\"None\", \"Version 3 of the text\\nVersion 3 of the text\\nVersion 3 of the text\"], \"mime_type\": [\"None\", \"application/pdf\"], \"checksum\": [\"None\", \"d1191053a3615ade6dedbba8d41642e5dcff528948e7be55b886f11a79d4dcbb\"], \"page_count\": [\"None\", \"3\"], \"created\": [\"None\", \"2024-03-31\"], \"added\": [\"None\", \"2026-12-26 11:05:21.299649\"], \"original_filename\": [\"None\", \"v3.pdf\"], \"root_document\": [\"None\", \"1\"], \"version_index\": [\"None\", \"3\"], \"version_label\": [\"None\", \"Version 3\"], \"custom_fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"share_links\": [\"None\", \"documents.ShareLink.None\"], \"versions\": [\"None\", \"documents.Document.None\"], \"notes\": [\"None\", \"documents.Note.None\"], \"barcodes\": [\"None\", \"documents.DocumentBarcode.None\"], \"workflow_runs\": [\"None\", \"documents.WorkflowRun.None\"], \"id\": [\"None\", \"10\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"owner\": [\"None\", \"2\"], \"correspondent\": [\"None\", \"None\"], \"storage_path\": [\"None\", \"None\"], \"title\": [\"None\", \"Kontoauszug M\\u00e4rz 2024\"]}','2026-12-26 11:05:21.313858',2,17,NULL,NULL,NULL,NULL,'',NULL,'root@localhost');
INSERT INTO `auditlog_logentry` VALUES (86,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März 2024',1,'{\"Version Added\": [\"None\", 10]}','2026-12-26 11:05:21.330395',2,17,NULL,'{\"reason\": \"Version added\", \"version_id\": 10}',NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (87,'10',10,'2024-03-31 Kontoauszug März 2024',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Inbox\"]}}','2026-12-26 11:05:21.348349',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (88,'10',10,'2024-03-31 Kontoauszug März 2024',1,'{\"filename\": [\"None\", \"2024/Kontoauszug M\\u00e4rz 2024_v4.pdf\"]}','2026-12-26 11:05:21.508028',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (89,'9',9,'2024-03-31 Kontoauszug März 2024',1,'{\"deleted_at\": [\"None\", \"2026-12-26 11:05:22.300640\"], \"transaction_id\": [\"None\", \"0e30f981-ef84-43f4-9c78-1daba08b4756\"]}','2026-12-26 11:05:22.327549',NULL,17,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (90,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März 2024',1,'{\"Version Deleted\": [\"None\", 9]}','2026-12-26 11:05:22.510030',2,17,'::ffff:172.24.0.4','{\"reason\": \"Version deleted\", \"version_id\": 9}',NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (91,'10',10,'2024-03-31 Kontoauszug März 2024',1,'{\"version_label\": [\"Version 3\", \"None\"]}','2026-12-26 11:05:22.890808',NULL,17,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (92,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März 2024',1,'{\"Version Label\": [\"Version 3\", null]}','2026-12-26 11:05:22.906705',2,17,'::ffff:172.24.0.4','{\"reason\": \"Version label updated\", \"version_id\": 10}',NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (93,'1',1,'First note 😀',0,'{\"id\": [\"None\", \"1\"], \"note\": [\"None\", \"First note \\ud83d\\ude00\"], \"format\": [\"None\", \"plain\"], \"created\": [\"None\", \"2026-12-26 11:05:23.222642\"], \"document\": [\"None\", \"1\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"user\": [\"None\", \"2\"]}','2026-12-26 11:05:23.227865',NULL,18,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (94,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März 2024',1,'{\"Note Added\": [\"None\", 1]}','2026-12-26 11:05:23.236757',NULL,17,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (95,'2',2,'**bold**',0,'{\"id\": [\"None\", \"2\"], \"note\": [\"None\", \"**bold**\"], \"format\": [\"None\", \"markdown\"], \"created\": [\"None\", \"2026-12-26 11:05:23.852795\"], \"document\": [\"None\", \"1\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"user\": [\"None\", \"6\"]}','2026-12-26 11:05:23.857797',NULL,18,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (96,'1',1,'2024-03-31 Äcme & Söhne Kontoauszug März 2024',1,'{\"Note Added\": [\"None\", 2]}','2026-12-26 11:05:23.866737',NULL,17,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (97,'3',3,'On a deleted document',0,'{\"id\": [\"None\", \"3\"], \"note\": [\"None\", \"On a deleted document\"], \"format\": [\"None\", \"plain\"], \"created\": [\"None\", \"2026-12-26 11:05:27.086109\"], \"document\": [\"None\", \"6\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"user\": [\"None\", \"2\"]}','2026-12-26 11:05:27.089192',NULL,18,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (98,'6',6,'2026-12-26 In the trash',1,'{\"Note Added\": [\"None\", 3]}','2026-12-26 11:05:27.098699',NULL,17,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (99,'3',3,'On a deleted document',1,'{\"deleted_at\": [\"None\", \"2026-12-26 11:05:27.966219\"], \"transaction_id\": [\"None\", \"c44e8918-2da9-467b-a2af-021643e7b497\"]}','2026-12-26 11:05:27.969187',NULL,18,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (100,'3',3,'On a deleted document',1,'{\"id\": [\"None\", \"3\"], \"note\": [\"None\", \"On a deleted document\"], \"format\": [\"None\", \"plain\"], \"created\": [\"None\", \"2026-12-26 11:05:27.086109\"], \"document\": [\"None\", \"6\"], \"deleted_at\": [\"None\", \"2026-12-26 11:05:27.966219\"], \"restored_at\": [\"None\", \"None\"], \"transaction_id\": [\"None\", \"c44e8918-2da9-467b-a2af-021643e7b497\"], \"user\": [\"None\", \"2\"]}','2026-12-26 11:05:27.980053',NULL,18,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (101,'6',6,'2026-12-26 In the trash',1,'{\"deleted_at\": [\"None\", \"2026-12-26 11:05:27.962291\"], \"transaction_id\": [\"None\", \"c44e8918-2da9-467b-a2af-021643e7b497\"]}','2026-12-26 11:05:27.993326',NULL,17,'::ffff:172.24.0.4',NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (104,'11',11,'2026-12-26T11:05:33.825154+00:00 Invoice 1',0,'{\"document_type\": [\"None\", \"None\"], \"content\": [\"None\", \"First mail\"], \"mime_type\": [\"None\", \"text/plain\"], \"checksum\": [\"None\", \"27ebde0075cd69dc659c50497acbdac6971177bdffe23e0172db6e32ebc695a9\"], \"created\": [\"None\", \"2026-12-26 11:05:33.825154+00:00\"], \"added\": [\"None\", \"2026-12-26 11:05:37.864745\"], \"original_filename\": [\"None\", \"mail.txt\"], \"root_document\": [\"None\", \"None\"], \"custom_fields\": [\"None\", \"documents.CustomFieldInstance.None\"], \"share_links\": [\"None\", \"documents.ShareLink.None\"], \"versions\": [\"None\", \"documents.Document.None\"], \"notes\": [\"None\", \"documents.Note.None\"], \"barcodes\": [\"None\", \"documents.DocumentBarcode.None\"], \"workflow_runs\": [\"None\", \"documents.WorkflowRun.None\"], \"id\": [\"None\", \"11\"], \"deleted_at\": [\"None\", \"None\"], \"restored_at\": [\"None\", \"None\"], \"owner\": [\"None\", \"None\"], \"correspondent\": [\"None\", \"None\"], \"storage_path\": [\"None\", \"None\"], \"title\": [\"None\", \"Invoice 1\"]}','2026-12-26 11:05:37.873709',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (105,'11',11,'2026-12-26T11:05:33.825154+00:00 City Hall Invoice 1',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Bank\"]}}','2026-12-26 11:05:37.896349',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (106,'11',11,'2026-12-26T11:05:33.825154+00:00 City Hall Invoice 1',1,'{\"document_type\": [\"None\", \"2\"], \"created\": [\"2026-12-26\", \"2026-12-26 11:05:33.825154+00:00\"], \"owner\": [\"None\", \"2\"], \"correspondent\": [\"None\", \"2\"]}','2026-12-26 11:05:37.905411',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (107,'11',11,'2026-12-26 City Hall Invoice 1',1,'{\"tags\": {\"type\": \"m2m\", \"operation\": \"add\", \"objects\": [\"Inbox\"]}}','2026-12-26 11:05:37.930821',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
INSERT INTO `auditlog_logentry` VALUES (108,'11',11,'2026-12-26 City Hall Invoice 1',1,'{\"filename\": [\"None\", \"2026/Invoice 1.txt\"]}','2026-12-26 11:05:38.259022',NULL,17,NULL,NULL,NULL,NULL,'',NULL,NULL);
CREATE TABLE `auth_group` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(150) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `name` (`name`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `auth_group` VALUES (2,'Büro');
INSERT INTO `auth_group` VALUES (1,'Readers');
CREATE TABLE `auth_group_permissions` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `group_id` int(11) NOT NULL,
  `permission_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `auth_group_permissions_group_id_permission_id_0cd325b0_uniq` (`group_id`,`permission_id`),
  KEY `auth_group_permissio_permission_id_84c5c92e_fk_auth_perm` (`permission_id`),
  CONSTRAINT `auth_group_permissio_permission_id_84c5c92e_fk_auth_perm` FOREIGN KEY (`permission_id`) REFERENCES `auth_permission` (`id`),
  CONSTRAINT `auth_group_permissions_group_id_b120cbf9_fk_auth_group_id` FOREIGN KEY (`group_id`) REFERENCES `auth_group` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=17 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `auth_group_permissions` VALUES (8,1,52);
INSERT INTO `auth_group_permissions` VALUES (9,1,56);
INSERT INTO `auth_group_permissions` VALUES (11,1,60);
INSERT INTO `auth_group_permissions` VALUES (1,1,64);
INSERT INTO `auth_group_permissions` VALUES (4,1,68);
INSERT INTO `auth_group_permissions` VALUES (6,1,72);
INSERT INTO `auth_group_permissions` VALUES (7,1,76);
INSERT INTO `auth_group_permissions` VALUES (10,1,88);
INSERT INTO `auth_group_permissions` VALUES (2,1,96);
INSERT INTO `auth_group_permissions` VALUES (3,1,97);
INSERT INTO `auth_group_permissions` VALUES (5,1,100);
INSERT INTO `auth_group_permissions` VALUES (16,2,29);
INSERT INTO `auth_group_permissions` VALUES (12,2,65);
INSERT INTO `auth_group_permissions` VALUES (13,2,66);
INSERT INTO `auth_group_permissions` VALUES (14,2,67);
INSERT INTO `auth_group_permissions` VALUES (15,2,68);
CREATE TABLE `auth_permission` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(255) NOT NULL,
  `content_type_id` int(11) NOT NULL,
  `codename` varchar(100) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `auth_permission_content_type_id_codename_01ab375a_uniq` (`content_type_id`,`codename`),
  CONSTRAINT `auth_permission_content_type_id_2f476e4b_fk_django_co` FOREIGN KEY (`content_type_id`) REFERENCES `django_content_type` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=179 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `auth_permission` VALUES (1,'',1,'add_emailaddress');
INSERT INTO `auth_permission` VALUES (2,'',1,'change_emailaddress');
INSERT INTO `auth_permission` VALUES (3,'',1,'delete_emailaddress');
INSERT INTO `auth_permission` VALUES (4,'',1,'view_emailaddress');
INSERT INTO `auth_permission` VALUES (5,'',2,'add_emailconfirmation');
INSERT INTO `auth_permission` VALUES (6,'',2,'change_emailconfirmation');
INSERT INTO `auth_permission` VALUES (7,'',2,'delete_emailconfirmation');
INSERT INTO `auth_permission` VALUES (8,'',2,'view_emailconfirmation');
INSERT INTO `auth_permission` VALUES (9,'',3,'add_logentry');
INSERT INTO `auth_permission` VALUES (10,'',3,'change_logentry');
INSERT INTO `auth_permission` VALUES (11,'',3,'delete_logentry');
INSERT INTO `auth_permission` VALUES (12,'',3,'view_logentry');
INSERT INTO `auth_permission` VALUES (13,'',4,'add_logentry');
INSERT INTO `auth_permission` VALUES (14,'',4,'change_logentry');
INSERT INTO `auth_permission` VALUES (15,'',4,'delete_logentry');
INSERT INTO `auth_permission` VALUES (16,'',4,'view_logentry');
INSERT INTO `auth_permission` VALUES (17,'',5,'add_permission');
INSERT INTO `auth_permission` VALUES (18,'',5,'change_permission');
INSERT INTO `auth_permission` VALUES (19,'',5,'delete_permission');
INSERT INTO `auth_permission` VALUES (20,'',5,'view_permission');
INSERT INTO `auth_permission` VALUES (21,'',6,'add_group');
INSERT INTO `auth_permission` VALUES (22,'',6,'change_group');
INSERT INTO `auth_permission` VALUES (23,'',6,'delete_group');
INSERT INTO `auth_permission` VALUES (24,'',6,'view_group');
INSERT INTO `auth_permission` VALUES (25,'',7,'add_user');
INSERT INTO `auth_permission` VALUES (26,'',7,'change_user');
INSERT INTO `auth_permission` VALUES (27,'',7,'delete_user');
INSERT INTO `auth_permission` VALUES (28,'',7,'view_user');
INSERT INTO `auth_permission` VALUES (29,'',8,'add_token');
INSERT INTO `auth_permission` VALUES (30,'',8,'change_token');
INSERT INTO `auth_permission` VALUES (31,'',8,'delete_token');
INSERT INTO `auth_permission` VALUES (32,'',8,'view_token');
INSERT INTO `auth_permission` VALUES (33,'',9,'add_tokenproxy');
INSERT INTO `auth_permission` VALUES (34,'',9,'change_tokenproxy');
INSERT INTO `auth_permission` VALUES (35,'',9,'delete_tokenproxy');
INSERT INTO `auth_permission` VALUES (36,'',9,'view_tokenproxy');
INSERT INTO `auth_permission` VALUES (37,'',10,'add_contenttype');
INSERT INTO `auth_permission` VALUES (38,'',10,'change_contenttype');
INSERT INTO `auth_permission` VALUES (39,'',10,'delete_contenttype');
INSERT INTO `auth_permission` VALUES (40,'',10,'view_contenttype');
INSERT INTO `auth_permission` VALUES (41,'',11,'add_workflowactionemail');
INSERT INTO `auth_permission` VALUES (42,'',11,'change_workflowactionemail');
INSERT INTO `auth_permission` VALUES (43,'',11,'delete_workflowactionemail');
INSERT INTO `auth_permission` VALUES (44,'',11,'view_workflowactionemail');
INSERT INTO `auth_permission` VALUES (45,'',12,'add_workflowactionwebhook');
INSERT INTO `auth_permission` VALUES (46,'',12,'change_workflowactionwebhook');
INSERT INTO `auth_permission` VALUES (47,'',12,'delete_workflowactionwebhook');
INSERT INTO `auth_permission` VALUES (48,'',12,'view_workflowactionwebhook');
INSERT INTO `auth_permission` VALUES (49,'',13,'add_correspondent');
INSERT INTO `auth_permission` VALUES (50,'',13,'change_correspondent');
INSERT INTO `auth_permission` VALUES (51,'',13,'delete_correspondent');
INSERT INTO `auth_permission` VALUES (52,'',13,'view_correspondent');
INSERT INTO `auth_permission` VALUES (53,'',14,'add_documenttype');
INSERT INTO `auth_permission` VALUES (54,'',14,'change_documenttype');
INSERT INTO `auth_permission` VALUES (55,'',14,'delete_documenttype');
INSERT INTO `auth_permission` VALUES (56,'',14,'view_documenttype');
INSERT INTO `auth_permission` VALUES (57,'',15,'add_storagepath');
INSERT INTO `auth_permission` VALUES (58,'',15,'change_storagepath');
INSERT INTO `auth_permission` VALUES (59,'',15,'delete_storagepath');
INSERT INTO `auth_permission` VALUES (60,'',15,'view_storagepath');
INSERT INTO `auth_permission` VALUES (61,'',16,'add_tag');
INSERT INTO `auth_permission` VALUES (62,'',16,'change_tag');
INSERT INTO `auth_permission` VALUES (63,'',16,'delete_tag');
INSERT INTO `auth_permission` VALUES (64,'',16,'view_tag');
INSERT INTO `auth_permission` VALUES (65,'',17,'add_document');
INSERT INTO `auth_permission` VALUES (66,'',17,'change_document');
INSERT INTO `auth_permission` VALUES (67,'',17,'delete_document');
INSERT INTO `auth_permission` VALUES (68,'',17,'view_document');
INSERT INTO `auth_permission` VALUES (69,'',18,'add_note');
INSERT INTO `auth_permission` VALUES (70,'',18,'change_note');
INSERT INTO `auth_permission` VALUES (71,'',18,'delete_note');
INSERT INTO `auth_permission` VALUES (72,'',18,'view_note');
INSERT INTO `auth_permission` VALUES (73,'',19,'add_customfield');
INSERT INTO `auth_permission` VALUES (74,'',19,'change_customfield');
INSERT INTO `auth_permission` VALUES (75,'',19,'delete_customfield');
INSERT INTO `auth_permission` VALUES (76,'',19,'view_customfield');
INSERT INTO `auth_permission` VALUES (77,'',20,'add_customfieldinstance');
INSERT INTO `auth_permission` VALUES (78,'',20,'change_customfieldinstance');
INSERT INTO `auth_permission` VALUES (79,'',20,'delete_customfieldinstance');
INSERT INTO `auth_permission` VALUES (80,'',20,'view_customfieldinstance');
INSERT INTO `auth_permission` VALUES (81,'',21,'add_paperlesstask');
INSERT INTO `auth_permission` VALUES (82,'',21,'change_paperlesstask');
INSERT INTO `auth_permission` VALUES (83,'',21,'delete_paperlesstask');
INSERT INTO `auth_permission` VALUES (84,'',21,'view_paperlesstask');
INSERT INTO `auth_permission` VALUES (85,'',22,'add_savedview');
INSERT INTO `auth_permission` VALUES (86,'',22,'change_savedview');
INSERT INTO `auth_permission` VALUES (87,'',22,'delete_savedview');
INSERT INTO `auth_permission` VALUES (88,'',22,'view_savedview');
INSERT INTO `auth_permission` VALUES (89,'',23,'add_savedviewfilterrule');
INSERT INTO `auth_permission` VALUES (90,'',23,'change_savedviewfilterrule');
INSERT INTO `auth_permission` VALUES (91,'',23,'delete_savedviewfilterrule');
INSERT INTO `auth_permission` VALUES (92,'',23,'view_savedviewfilterrule');
INSERT INTO `auth_permission` VALUES (93,'',24,'add_sharelink');
INSERT INTO `auth_permission` VALUES (94,'',24,'change_sharelink');
INSERT INTO `auth_permission` VALUES (95,'',24,'delete_sharelink');
INSERT INTO `auth_permission` VALUES (96,'',24,'view_sharelink');
INSERT INTO `auth_permission` VALUES (97,'',25,'add_uisettings');
INSERT INTO `auth_permission` VALUES (98,'',25,'change_uisettings');
INSERT INTO `auth_permission` VALUES (99,'',25,'delete_uisettings');
INSERT INTO `auth_permission` VALUES (100,'',25,'view_uisettings');
INSERT INTO `auth_permission` VALUES (101,'',26,'add_workflowaction');
INSERT INTO `auth_permission` VALUES (102,'',26,'change_workflowaction');
INSERT INTO `auth_permission` VALUES (103,'',26,'delete_workflowaction');
INSERT INTO `auth_permission` VALUES (104,'',26,'view_workflowaction');
INSERT INTO `auth_permission` VALUES (105,'',27,'add_workflow');
INSERT INTO `auth_permission` VALUES (106,'',27,'change_workflow');
INSERT INTO `auth_permission` VALUES (107,'',27,'delete_workflow');
INSERT INTO `auth_permission` VALUES (108,'',27,'view_workflow');
INSERT INTO `auth_permission` VALUES (109,'',28,'add_workflowrun');
INSERT INTO `auth_permission` VALUES (110,'',28,'change_workflowrun');
INSERT INTO `auth_permission` VALUES (111,'',28,'delete_workflowrun');
INSERT INTO `auth_permission` VALUES (112,'',28,'view_workflowrun');
INSERT INTO `auth_permission` VALUES (113,'',29,'add_workflowtrigger');
INSERT INTO `auth_permission` VALUES (114,'',29,'change_workflowtrigger');
INSERT INTO `auth_permission` VALUES (115,'',29,'delete_workflowtrigger');
INSERT INTO `auth_permission` VALUES (116,'',29,'view_workflowtrigger');
INSERT INTO `auth_permission` VALUES (117,'',30,'add_sharelinkbundle');
INSERT INTO `auth_permission` VALUES (118,'',30,'change_sharelinkbundle');
INSERT INTO `auth_permission` VALUES (119,'',30,'delete_sharelinkbundle');
INSERT INTO `auth_permission` VALUES (120,'',30,'view_sharelinkbundle');
INSERT INTO `auth_permission` VALUES (121,'',31,'add_mailaccount');
INSERT INTO `auth_permission` VALUES (122,'',31,'change_mailaccount');
INSERT INTO `auth_permission` VALUES (123,'',31,'delete_mailaccount');
INSERT INTO `auth_permission` VALUES (124,'',31,'view_mailaccount');
INSERT INTO `auth_permission` VALUES (125,'',32,'add_mailrule');
INSERT INTO `auth_permission` VALUES (126,'',32,'change_mailrule');
INSERT INTO `auth_permission` VALUES (127,'',32,'delete_mailrule');
INSERT INTO `auth_permission` VALUES (128,'',32,'view_mailrule');
INSERT INTO `auth_permission` VALUES (129,'',33,'add_processedmail');
INSERT INTO `auth_permission` VALUES (130,'',33,'change_processedmail');
INSERT INTO `auth_permission` VALUES (131,'',33,'delete_processedmail');
INSERT INTO `auth_permission` VALUES (132,'',33,'view_processedmail');
INSERT INTO `auth_permission` VALUES (133,'',34,'add_session');
INSERT INTO `auth_permission` VALUES (134,'',34,'change_session');
INSERT INTO `auth_permission` VALUES (135,'',34,'delete_session');
INSERT INTO `auth_permission` VALUES (136,'',34,'view_session');
INSERT INTO `auth_permission` VALUES (137,'',35,'add_applicationconfiguration');
INSERT INTO `auth_permission` VALUES (138,'',35,'change_applicationconfiguration');
INSERT INTO `auth_permission` VALUES (139,'',35,'delete_applicationconfiguration');
INSERT INTO `auth_permission` VALUES (140,'',35,'view_applicationconfiguration');
INSERT INTO `auth_permission` VALUES (141,'',35,'view_global_statistics');
INSERT INTO `auth_permission` VALUES (142,'',35,'view_system_monitoring');
INSERT INTO `auth_permission` VALUES (143,'',36,'add_documentbarcode');
INSERT INTO `auth_permission` VALUES (144,'',36,'change_documentbarcode');
INSERT INTO `auth_permission` VALUES (145,'',36,'delete_documentbarcode');
INSERT INTO `auth_permission` VALUES (146,'',36,'view_documentbarcode');
INSERT INTO `auth_permission` VALUES (147,'',37,'add_ocrtemplate');
INSERT INTO `auth_permission` VALUES (148,'',37,'change_ocrtemplate');
INSERT INTO `auth_permission` VALUES (149,'',37,'delete_ocrtemplate');
INSERT INTO `auth_permission` VALUES (150,'',37,'view_ocrtemplate');
INSERT INTO `auth_permission` VALUES (151,'',38,'add_ocrtemplatezone');
INSERT INTO `auth_permission` VALUES (152,'',38,'change_ocrtemplatezone');
INSERT INTO `auth_permission` VALUES (153,'',38,'delete_ocrtemplatezone');
INSERT INTO `auth_permission` VALUES (154,'',38,'view_ocrtemplatezone');
INSERT INTO `auth_permission` VALUES (155,'',39,'add_groupobjectpermission');
INSERT INTO `auth_permission` VALUES (156,'',39,'change_groupobjectpermission');
INSERT INTO `auth_permission` VALUES (157,'',39,'delete_groupobjectpermission');
INSERT INTO `auth_permission` VALUES (158,'',39,'view_groupobjectpermission');
INSERT INTO `auth_permission` VALUES (159,'',40,'add_userobjectpermission');
INSERT INTO `auth_permission` VALUES (160,'',40,'change_userobjectpermission');
INSERT INTO `auth_permission` VALUES (161,'',40,'delete_userobjectpermission');
INSERT INTO `auth_permission` VALUES (162,'',40,'view_userobjectpermission');
INSERT INTO `auth_permission` VALUES (163,'',41,'add_socialaccount');
INSERT INTO `auth_permission` VALUES (164,'',41,'change_socialaccount');
INSERT INTO `auth_permission` VALUES (165,'',41,'delete_socialaccount');
INSERT INTO `auth_permission` VALUES (166,'',41,'view_socialaccount');
INSERT INTO `auth_permission` VALUES (167,'',42,'add_socialapp');
INSERT INTO `auth_permission` VALUES (168,'',42,'change_socialapp');
INSERT INTO `auth_permission` VALUES (169,'',42,'delete_socialapp');
INSERT INTO `auth_permission` VALUES (170,'',42,'view_socialapp');
INSERT INTO `auth_permission` VALUES (171,'',43,'add_socialtoken');
INSERT INTO `auth_permission` VALUES (172,'',43,'change_socialtoken');
INSERT INTO `auth_permission` VALUES (173,'',43,'delete_socialtoken');
INSERT INTO `auth_permission` VALUES (174,'',43,'view_socialtoken');
INSERT INTO `auth_permission` VALUES (175,'',44,'add_authenticator');
INSERT INTO `auth_permission` VALUES (176,'',44,'change_authenticator');
INSERT INTO `auth_permission` VALUES (177,'',44,'delete_authenticator');
INSERT INTO `auth_permission` VALUES (178,'',44,'view_authenticator');
CREATE TABLE `auth_user` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `password` varchar(128) NOT NULL,
  `last_login` datetime(6) DEFAULT NULL,
  `is_superuser` tinyint(1) NOT NULL,
  `username` varchar(150) NOT NULL,
  `first_name` varchar(150) NOT NULL,
  `last_name` varchar(150) NOT NULL,
  `email` varchar(254) NOT NULL,
  `is_staff` tinyint(1) NOT NULL,
  `is_active` tinyint(1) NOT NULL,
  `date_joined` datetime(6) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `username` (`username`)
) ENGINE=InnoDB AUTO_INCREMENT=9 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `auth_user` VALUES (1,'!',NULL,0,'AnonymousUser','','','',0,1,'2026-12-26 11:01:34.964166');
INSERT INTO `auth_user` VALUES (2,'removed',NULL,1,'admin','','','root@localhost',1,1,'2026-12-26 11:01:43.750423');
INSERT INTO `auth_user` VALUES (3,'removed',NULL,0,'anna','Anna','Muster','anna@example.test',0,1,'2026-12-26 11:02:43.266278');
INSERT INTO `auth_user` VALUES (4,'removed',NULL,0,'bert','','','',1,1,'2026-12-26 11:02:43.955566');
INSERT INTO `auth_user` VALUES (5,'removed',NULL,0,'former','','','',0,0,'2026-12-26 11:02:45.455830');
INSERT INTO `auth_user` VALUES (6,'removed',NULL,1,'tina','','','tina@example.test',0,1,'2026-12-26 11:02:47.528471');
INSERT INTO `auth_user` VALUES (7,'',NULL,0,'nobody','','','',0,1,'2026-12-26 11:02:48.109645');
INSERT INTO `auth_user` VALUES (8,'!','2026-12-26 11:05:44.102404',0,'kilgore','Kilgore','Trout','kilgore@kilgore.trout',0,1,'2026-12-26 11:05:44.043976');
CREATE TABLE `auth_user_groups` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `user_id` int(11) NOT NULL,
  `group_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `auth_user_groups_user_id_group_id_94350c0c_uniq` (`user_id`,`group_id`),
  KEY `auth_user_groups_group_id_97559544_fk_auth_group_id` (`group_id`),
  CONSTRAINT `auth_user_groups_group_id_97559544_fk_auth_group_id` FOREIGN KEY (`group_id`) REFERENCES `auth_group` (`id`),
  CONSTRAINT `auth_user_groups_user_id_6a12ed8b_fk_auth_user_id` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=4 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `auth_user_groups` VALUES (1,3,1);
INSERT INTO `auth_user_groups` VALUES (2,3,2);
INSERT INTO `auth_user_groups` VALUES (3,4,1);
CREATE TABLE `auth_user_user_permissions` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `user_id` int(11) NOT NULL,
  `permission_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `auth_user_user_permissions_user_id_permission_id_14a6b632_uniq` (`user_id`,`permission_id`),
  KEY `auth_user_user_permi_permission_id_1fbb5f2c_fk_auth_perm` (`permission_id`),
  CONSTRAINT `auth_user_user_permi_permission_id_1fbb5f2c_fk_auth_perm` FOREIGN KEY (`permission_id`) REFERENCES `auth_permission` (`id`),
  CONSTRAINT `auth_user_user_permissions_user_id_a95ead1b_fk_auth_user_id` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=29 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `auth_user_user_permissions` VALUES (1,3,49);
INSERT INTO `auth_user_user_permissions` VALUES (2,3,50);
INSERT INTO `auth_user_user_permissions` VALUES (3,3,51);
INSERT INTO `auth_user_user_permissions` VALUES (4,3,53);
INSERT INTO `auth_user_user_permissions` VALUES (5,3,54);
INSERT INTO `auth_user_user_permissions` VALUES (6,3,55);
INSERT INTO `auth_user_user_permissions` VALUES (7,3,57);
INSERT INTO `auth_user_user_permissions` VALUES (8,3,58);
INSERT INTO `auth_user_user_permissions` VALUES (9,3,59);
INSERT INTO `auth_user_user_permissions` VALUES (10,3,61);
INSERT INTO `auth_user_user_permissions` VALUES (11,3,62);
INSERT INTO `auth_user_user_permissions` VALUES (12,3,63);
INSERT INTO `auth_user_user_permissions` VALUES (13,3,65);
INSERT INTO `auth_user_user_permissions` VALUES (14,3,66);
INSERT INTO `auth_user_user_permissions` VALUES (15,3,67);
INSERT INTO `auth_user_user_permissions` VALUES (16,3,69);
INSERT INTO `auth_user_user_permissions` VALUES (17,3,70);
INSERT INTO `auth_user_user_permissions` VALUES (18,3,71);
INSERT INTO `auth_user_user_permissions` VALUES (19,3,73);
INSERT INTO `auth_user_user_permissions` VALUES (20,3,74);
INSERT INTO `auth_user_user_permissions` VALUES (21,3,75);
INSERT INTO `auth_user_user_permissions` VALUES (22,3,85);
INSERT INTO `auth_user_user_permissions` VALUES (23,3,86);
INSERT INTO `auth_user_user_permissions` VALUES (24,3,87);
INSERT INTO `auth_user_user_permissions` VALUES (25,3,93);
INSERT INTO `auth_user_user_permissions` VALUES (26,3,94);
INSERT INTO `auth_user_user_permissions` VALUES (27,3,95);
INSERT INTO `auth_user_user_permissions` VALUES (28,4,16);
CREATE TABLE `authtoken_token` (
  `key` varchar(40) NOT NULL,
  `created` datetime(6) NOT NULL,
  `user_id` int(11) NOT NULL,
  PRIMARY KEY (`key`),
  UNIQUE KEY `user_id` (`user_id`),
  CONSTRAINT `authtoken_token_user_id_35299eff_fk_auth_user_id` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `authtoken_token` VALUES ('removed 2','2026-12-26 11:02:48.460698',2);
INSERT INTO `authtoken_token` VALUES ('removed 3','2026-12-26 11:02:48.815281',3);
INSERT INTO `authtoken_token` VALUES ('removed 6','2026-12-26 11:05:43.513000',6);
CREATE TABLE `django_content_type` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `app_label` varchar(100) NOT NULL,
  `model` varchar(100) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `django_content_type_app_label_model_76bd3d3b_uniq` (`app_label`,`model`)
) ENGINE=InnoDB AUTO_INCREMENT=45 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `django_content_type` VALUES (1,'account','emailaddress');
INSERT INTO `django_content_type` VALUES (2,'account','emailconfirmation');
INSERT INTO `django_content_type` VALUES (3,'admin','logentry');
INSERT INTO `django_content_type` VALUES (4,'auditlog','logentry');
INSERT INTO `django_content_type` VALUES (6,'auth','group');
INSERT INTO `django_content_type` VALUES (5,'auth','permission');
INSERT INTO `django_content_type` VALUES (7,'auth','user');
INSERT INTO `django_content_type` VALUES (8,'authtoken','token');
INSERT INTO `django_content_type` VALUES (9,'authtoken','tokenproxy');
INSERT INTO `django_content_type` VALUES (10,'contenttypes','contenttype');
INSERT INTO `django_content_type` VALUES (13,'documents','correspondent');
INSERT INTO `django_content_type` VALUES (19,'documents','customfield');
INSERT INTO `django_content_type` VALUES (20,'documents','customfieldinstance');
INSERT INTO `django_content_type` VALUES (17,'documents','document');
INSERT INTO `django_content_type` VALUES (36,'documents','documentbarcode');
INSERT INTO `django_content_type` VALUES (14,'documents','documenttype');
INSERT INTO `django_content_type` VALUES (18,'documents','note');
INSERT INTO `django_content_type` VALUES (37,'documents','ocrtemplate');
INSERT INTO `django_content_type` VALUES (38,'documents','ocrtemplatezone');
INSERT INTO `django_content_type` VALUES (21,'documents','paperlesstask');
INSERT INTO `django_content_type` VALUES (22,'documents','savedview');
INSERT INTO `django_content_type` VALUES (23,'documents','savedviewfilterrule');
INSERT INTO `django_content_type` VALUES (24,'documents','sharelink');
INSERT INTO `django_content_type` VALUES (30,'documents','sharelinkbundle');
INSERT INTO `django_content_type` VALUES (15,'documents','storagepath');
INSERT INTO `django_content_type` VALUES (16,'documents','tag');
INSERT INTO `django_content_type` VALUES (25,'documents','uisettings');
INSERT INTO `django_content_type` VALUES (27,'documents','workflow');
INSERT INTO `django_content_type` VALUES (26,'documents','workflowaction');
INSERT INTO `django_content_type` VALUES (11,'documents','workflowactionemail');
INSERT INTO `django_content_type` VALUES (12,'documents','workflowactionwebhook');
INSERT INTO `django_content_type` VALUES (28,'documents','workflowrun');
INSERT INTO `django_content_type` VALUES (29,'documents','workflowtrigger');
INSERT INTO `django_content_type` VALUES (39,'guardian','groupobjectpermission');
INSERT INTO `django_content_type` VALUES (40,'guardian','userobjectpermission');
INSERT INTO `django_content_type` VALUES (44,'mfa','authenticator');
INSERT INTO `django_content_type` VALUES (35,'paperless','applicationconfiguration');
INSERT INTO `django_content_type` VALUES (31,'paperless_mail','mailaccount');
INSERT INTO `django_content_type` VALUES (32,'paperless_mail','mailrule');
INSERT INTO `django_content_type` VALUES (33,'paperless_mail','processedmail');
INSERT INTO `django_content_type` VALUES (34,'sessions','session');
INSERT INTO `django_content_type` VALUES (41,'socialaccount','socialaccount');
INSERT INTO `django_content_type` VALUES (42,'socialaccount','socialapp');
INSERT INTO `django_content_type` VALUES (43,'socialaccount','socialtoken');
CREATE TABLE `django_migrations` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `app` varchar(255) NOT NULL,
  `name` varchar(255) NOT NULL,
  `applied` datetime(6) NOT NULL,
  PRIMARY KEY (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=252 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `django_migrations` VALUES (1,'contenttypes','0001_initial','2026-12-26 10:59:03.429485');
INSERT INTO `django_migrations` VALUES (2,'auth','0001_initial','2026-12-26 10:59:06.390090');
INSERT INTO `django_migrations` VALUES (3,'account','0001_initial','2026-12-26 10:59:07.179221');
INSERT INTO `django_migrations` VALUES (4,'account','0002_email_max_length','2026-12-26 10:59:07.348189');
INSERT INTO `django_migrations` VALUES (5,'account','0003_alter_emailaddress_create_unique_verified_email','2026-12-26 10:59:07.554754');
INSERT INTO `django_migrations` VALUES (6,'account','0004_alter_emailaddress_drop_unique_email','2026-12-26 10:59:07.706657');
INSERT INTO `django_migrations` VALUES (7,'account','0005_emailaddress_idx_upper_email','2026-12-26 10:59:07.719388');
INSERT INTO `django_migrations` VALUES (8,'account','0006_emailaddress_lower','2026-12-26 10:59:07.825766');
INSERT INTO `django_migrations` VALUES (9,'account','0007_emailaddress_idx_email','2026-12-26 10:59:08.046187');
INSERT INTO `django_migrations` VALUES (10,'account','0008_emailaddress_unique_primary_email_fixup','2026-12-26 10:59:08.070768');
INSERT INTO `django_migrations` VALUES (11,'account','0009_emailaddress_unique_primary_email','2026-12-26 10:59:08.080340');
INSERT INTO `django_migrations` VALUES (12,'admin','0001_initial','2026-12-26 10:59:08.658102');
INSERT INTO `django_migrations` VALUES (13,'admin','0002_logentry_remove_auto_add','2026-12-26 10:59:08.676914');
INSERT INTO `django_migrations` VALUES (14,'admin','0003_logentry_add_action_flag_choices','2026-12-26 10:59:08.740769');
INSERT INTO `django_migrations` VALUES (15,'auditlog','0001_initial','2026-12-26 10:59:09.575840');
INSERT INTO `django_migrations` VALUES (16,'auditlog','0002_auto_support_long_primary_keys','2026-12-26 10:59:10.133064');
INSERT INTO `django_migrations` VALUES (17,'auditlog','0003_logentry_remote_addr','2026-12-26 10:59:10.355095');
INSERT INTO `django_migrations` VALUES (18,'auditlog','0004_logentry_detailed_object_repr','2026-12-26 10:59:10.717869');
INSERT INTO `django_migrations` VALUES (19,'auditlog','0005_logentry_additional_data_verbose_name','2026-12-26 10:59:10.736029');
INSERT INTO `django_migrations` VALUES (20,'auditlog','0006_object_pk_index','2026-12-26 10:59:11.348704');
INSERT INTO `django_migrations` VALUES (21,'auditlog','0007_object_pk_type','2026-12-26 10:59:11.368818');
INSERT INTO `django_migrations` VALUES (22,'auditlog','0008_action_index','2026-12-26 10:59:11.678654');
INSERT INTO `django_migrations` VALUES (23,'auditlog','0009_alter_logentry_additional_data','2026-12-26 10:59:11.699955');
INSERT INTO `django_migrations` VALUES (24,'auditlog','0010_alter_logentry_timestamp','2026-12-26 10:59:11.878313');
INSERT INTO `django_migrations` VALUES (25,'auditlog','0011_logentry_serialized_data','2026-12-26 10:59:12.024274');
INSERT INTO `django_migrations` VALUES (26,'auditlog','0012_add_logentry_action_access','2026-12-26 10:59:12.063189');
INSERT INTO `django_migrations` VALUES (27,'auditlog','0013_alter_logentry_timestamp','2026-12-26 10:59:12.125580');
INSERT INTO `django_migrations` VALUES (28,'auditlog','0014_logentry_cid','2026-12-26 10:59:12.512982');
INSERT INTO `django_migrations` VALUES (29,'auditlog','0015_alter_logentry_changes','2026-12-26 10:59:13.521984');
INSERT INTO `django_migrations` VALUES (30,'auditlog','0016_logentry_remote_port','2026-12-26 10:59:13.673240');
INSERT INTO `django_migrations` VALUES (31,'auditlog','0017_add_actor_email','2026-12-26 10:59:13.881849');
INSERT INTO `django_migrations` VALUES (32,'contenttypes','0002_remove_content_type_name','2026-12-26 10:59:14.442020');
INSERT INTO `django_migrations` VALUES (33,'auth','0002_alter_permission_name_max_length','2026-12-26 10:59:14.716144');
INSERT INTO `django_migrations` VALUES (34,'auth','0003_alter_user_email_max_length','2026-12-26 10:59:15.021646');
INSERT INTO `django_migrations` VALUES (35,'auth','0004_alter_user_username_opts','2026-12-26 10:59:15.036619');
INSERT INTO `django_migrations` VALUES (36,'auth','0005_alter_user_last_login_null','2026-12-26 10:59:15.243070');
INSERT INTO `django_migrations` VALUES (37,'auth','0006_require_contenttypes_0002','2026-12-26 10:59:15.279619');
INSERT INTO `django_migrations` VALUES (38,'auth','0007_alter_validators_add_error_messages','2026-12-26 10:59:15.292264');
INSERT INTO `django_migrations` VALUES (39,'auth','0008_alter_user_username_max_length','2026-12-26 10:59:15.435829');
INSERT INTO `django_migrations` VALUES (40,'auth','0009_alter_user_last_name_max_length','2026-12-26 10:59:15.604213');
INSERT INTO `django_migrations` VALUES (41,'auth','0010_alter_group_name_max_length','2026-12-26 10:59:15.789679');
INSERT INTO `django_migrations` VALUES (42,'auth','0011_update_proxy_permissions','2026-12-26 10:59:15.803629');
INSERT INTO `django_migrations` VALUES (43,'auth','0012_alter_user_first_name_max_length','2026-12-26 10:59:16.021961');
INSERT INTO `django_migrations` VALUES (44,'authtoken','0001_initial','2026-12-26 10:59:16.356871');
INSERT INTO `django_migrations` VALUES (45,'authtoken','0002_auto_20160226_1747','2026-12-26 10:59:16.454796');
INSERT INTO `django_migrations` VALUES (46,'authtoken','0003_tokenproxy','2026-12-26 10:59:16.464802');
INSERT INTO `django_migrations` VALUES (47,'authtoken','0004_alter_tokenproxy_options','2026-12-26 10:59:16.479298');
INSERT INTO `django_migrations` VALUES (48,'documents','0001_initial','2026-12-26 10:59:53.170755');
INSERT INTO `django_migrations` VALUES (49,'documents','0002_auto_20151226_1316','2026-12-26 10:59:53.206660');
INSERT INTO `django_migrations` VALUES (50,'documents','0003_sender','2026-12-26 10:59:53.209478');
INSERT INTO `django_migrations` VALUES (51,'documents','0004_auto_20160114_1844','2026-12-26 10:59:53.211963');
INSERT INTO `django_migrations` VALUES (52,'documents','0004_auto_20160114_1844_squashed_0011_auto_20160303_1929','2026-12-26 10:59:53.214969');
INSERT INTO `django_migrations` VALUES (53,'documents','0005_auto_20160123_0313','2026-12-26 10:59:53.217488');
INSERT INTO `django_migrations` VALUES (54,'documents','0006_auto_20160123_0430','2026-12-26 10:59:53.228965');
INSERT INTO `django_migrations` VALUES (55,'documents','0007_auto_20160126_2114','2026-12-26 10:59:53.346927');
INSERT INTO `django_migrations` VALUES (56,'documents','0008_document_file_type','2026-12-26 10:59:53.360776');
INSERT INTO `django_migrations` VALUES (57,'documents','0009_auto_20160214_0040','2026-12-26 10:59:53.369495');
INSERT INTO `django_migrations` VALUES (58,'documents','0010_log','2026-12-26 10:59:53.380363');
INSERT INTO `django_migrations` VALUES (59,'documents','0011_auto_20160303_1929','2026-12-26 10:59:53.391909');
INSERT INTO `django_migrations` VALUES (60,'documents','0012_auto_20160305_0040','2026-12-26 10:59:53.395861');
INSERT INTO `django_migrations` VALUES (61,'documents','0013_auto_20160325_2111','2026-12-26 10:59:53.400613');
INSERT INTO `django_migrations` VALUES (62,'documents','0014_document_checksum','2026-12-26 10:59:53.406044');
INSERT INTO `django_migrations` VALUES (63,'documents','0015_add_insensitive_to_match','2026-12-26 10:59:53.412240');
INSERT INTO `django_migrations` VALUES (64,'documents','0015_add_insensitive_to_match_squashed_0018_auto_20170715_1712','2026-12-26 10:59:53.417204');
INSERT INTO `django_migrations` VALUES (65,'documents','0016_auto_20170325_1558','2026-12-26 10:59:53.421365');
INSERT INTO `django_migrations` VALUES (66,'documents','0017_auto_20170512_0507','2026-12-26 10:59:53.424375');
INSERT INTO `django_migrations` VALUES (67,'documents','0018_auto_20170715_1712','2026-12-26 10:59:53.429237');
INSERT INTO `django_migrations` VALUES (68,'documents','0019_add_consumer_user','2026-12-26 10:59:53.433560');
INSERT INTO `django_migrations` VALUES (69,'documents','0020_document_added','2026-12-26 10:59:53.436817');
INSERT INTO `django_migrations` VALUES (70,'documents','0021_document_storage_type','2026-12-26 10:59:53.439802');
INSERT INTO `django_migrations` VALUES (71,'documents','0022_auto_20181007_1420','2026-12-26 10:59:53.443501');
INSERT INTO `django_migrations` VALUES (72,'documents','0023_document_current_filename','2026-12-26 10:59:53.448500');
INSERT INTO `django_migrations` VALUES (73,'documents','1000_update_paperless_all','2026-12-26 10:59:53.452131');
INSERT INTO `django_migrations` VALUES (74,'documents','1001_auto_20201109_1636','2026-12-26 10:59:53.455091');
INSERT INTO `django_migrations` VALUES (75,'documents','1002_auto_20201111_1105','2026-12-26 10:59:53.460608');
INSERT INTO `django_migrations` VALUES (76,'documents','1003_mime_types','2026-12-26 10:59:53.565364');
INSERT INTO `django_migrations` VALUES (77,'documents','1004_sanity_check_schedule','2026-12-26 10:59:53.581093');
INSERT INTO `django_migrations` VALUES (78,'documents','1005_checksums','2026-12-26 10:59:53.597485');
INSERT INTO `django_migrations` VALUES (79,'documents','1006_auto_20201208_2209','2026-12-26 10:59:53.607120');
INSERT INTO `django_migrations` VALUES (80,'documents','1006_auto_20201208_2209_squashed_1011_auto_20210101_2340','2026-12-26 10:59:53.612147');
INSERT INTO `django_migrations` VALUES (81,'documents','1007_savedview_savedviewfilterrule','2026-12-26 10:59:53.616108');
INSERT INTO `django_migrations` VALUES (82,'documents','1008_auto_20201216_1736','2026-12-26 10:59:53.618995');
INSERT INTO `django_migrations` VALUES (83,'documents','1009_auto_20201216_2005','2026-12-26 10:59:53.628194');
INSERT INTO `django_migrations` VALUES (84,'documents','1010_auto_20210101_2159','2026-12-26 10:59:53.633773');
INSERT INTO `django_migrations` VALUES (85,'documents','1011_auto_20210101_2340','2026-12-26 10:59:53.638324');
INSERT INTO `django_migrations` VALUES (86,'documents','1012_fix_archive_files','2026-12-26 10:59:53.642828');
INSERT INTO `django_migrations` VALUES (87,'documents','1013_migrate_tag_colour','2026-12-26 10:59:53.649568');
INSERT INTO `django_migrations` VALUES (88,'documents','1014_auto_20210228_1614','2026-12-26 10:59:53.657237');
INSERT INTO `django_migrations` VALUES (89,'documents','1015_remove_null_characters','2026-12-26 10:59:53.664641');
INSERT INTO `django_migrations` VALUES (90,'documents','1016_auto_20210317_1351','2026-12-26 10:59:53.749617');
INSERT INTO `django_migrations` VALUES (91,'documents','1016_auto_20210317_1351_squashed_1020_merge_20220518_1839','2026-12-26 10:59:53.760706');
INSERT INTO `django_migrations` VALUES (92,'documents','1017_alter_savedviewfilterrule_rule_type','2026-12-26 10:59:53.765493');
INSERT INTO `django_migrations` VALUES (93,'documents','1018_alter_savedviewfilterrule_value','2026-12-26 10:59:53.773385');
INSERT INTO `django_migrations` VALUES (94,'documents','1019_storagepath_document_storage_path','2026-12-26 10:59:53.778724');
INSERT INTO `django_migrations` VALUES (95,'documents','1019_uisettings','2026-12-26 10:59:53.785136');
INSERT INTO `django_migrations` VALUES (96,'documents','1020_merge_20220518_1839','2026-12-26 10:59:53.789439');
INSERT INTO `django_migrations` VALUES (97,'documents','1021_webp_thumbnail_conversion','2026-12-26 10:59:53.799022');
INSERT INTO `django_migrations` VALUES (98,'documents','1022_paperlesstask','2026-12-26 10:59:53.803857');
INSERT INTO `django_migrations` VALUES (99,'documents','1022_paperlesstask_squashed_1036_alter_savedviewfilterrule_rule_type','2026-12-26 10:59:53.809388');
INSERT INTO `django_migrations` VALUES (100,'documents','1023_add_comments','2026-12-26 10:59:53.813210');
INSERT INTO `django_migrations` VALUES (101,'documents','1024_document_original_filename','2026-12-26 10:59:53.817987');
INSERT INTO `django_migrations` VALUES (102,'documents','1025_alter_savedviewfilterrule_rule_type','2026-12-26 10:59:53.821918');
INSERT INTO `django_migrations` VALUES (103,'documents','1026_transition_to_celery','2026-12-26 10:59:53.825252');
INSERT INTO `django_migrations` VALUES (104,'documents','1027_remove_paperlesstask_attempted_task_and_more','2026-12-26 10:59:53.828670');
INSERT INTO `django_migrations` VALUES (105,'documents','1028_remove_paperlesstask_task_args_and_more','2026-12-26 10:59:53.834172');
INSERT INTO `django_migrations` VALUES (106,'documents','1029_alter_document_archive_serial_number','2026-12-26 10:59:53.946272');
INSERT INTO `django_migrations` VALUES (107,'documents','1030_alter_paperlesstask_task_file_name','2026-12-26 10:59:53.961285');
INSERT INTO `django_migrations` VALUES (108,'documents','1031_remove_savedview_user_correspondent_owner_and_more','2026-12-26 10:59:53.968241');
INSERT INTO `django_migrations` VALUES (109,'documents','1032_alter_correspondent_matching_algorithm_and_more','2026-12-26 10:59:53.979260');
INSERT INTO `django_migrations` VALUES (110,'documents','1033_alter_documenttype_options_alter_tag_options_and_more','2026-12-26 10:59:53.993283');
INSERT INTO `django_migrations` VALUES (111,'documents','1034_alter_savedviewfilterrule_rule_type','2026-12-26 10:59:54.000255');
INSERT INTO `django_migrations` VALUES (112,'documents','1035_rename_comment_note','2026-12-26 10:59:54.006272');
INSERT INTO `django_migrations` VALUES (113,'documents','1036_alter_savedviewfilterrule_rule_type','2026-12-26 10:59:54.013785');
INSERT INTO `django_migrations` VALUES (114,'documents','1037_webp_encrypted_thumbnail_conversion','2026-12-26 10:59:54.018535');
INSERT INTO `django_migrations` VALUES (115,'documents','1038_sharelink','2026-12-26 10:59:54.022350');
INSERT INTO `django_migrations` VALUES (116,'documents','1039_consumptiontemplate','2026-12-26 10:59:54.025999');
INSERT INTO `django_migrations` VALUES (117,'documents','1040_customfield_customfieldinstance_and_more','2026-12-26 10:59:54.030809');
INSERT INTO `django_migrations` VALUES (118,'documents','1041_alter_consumptiontemplate_sources','2026-12-26 10:59:54.034993');
INSERT INTO `django_migrations` VALUES (119,'documents','1042_consumptiontemplate_assign_custom_fields_and_more','2026-12-26 10:59:54.038955');
INSERT INTO `django_migrations` VALUES (120,'documents','1043_alter_savedviewfilterrule_rule_type','2026-12-26 10:59:54.103203');
INSERT INTO `django_migrations` VALUES (121,'documents','1044_workflow_workflowaction_workflowtrigger_and_more','2026-12-26 10:59:54.110265');
INSERT INTO `django_migrations` VALUES (122,'documents','1045_alter_customfieldinstance_value_monetary','2026-12-26 10:59:54.113275');
INSERT INTO `django_migrations` VALUES (123,'documents','1045_alter_customfieldinstance_value_monetary_squashed_1049_document_deleted_at_document_restored_at','2026-12-26 10:59:54.117539');
INSERT INTO `django_migrations` VALUES (124,'documents','1046_workflowaction_remove_all_correspondents_and_more','2026-12-26 10:59:54.128377');
INSERT INTO `django_migrations` VALUES (125,'documents','1047_savedview_display_mode_and_more','2026-12-26 10:59:54.141206');
INSERT INTO `django_migrations` VALUES (126,'documents','1048_alter_savedviewfilterrule_rule_type','2026-12-26 10:59:54.151255');
INSERT INTO `django_migrations` VALUES (127,'documents','1049_document_deleted_at_document_restored_at','2026-12-26 10:59:54.157145');
INSERT INTO `django_migrations` VALUES (128,'documents','1050_customfield_extra_data_and_more','2026-12-26 10:59:54.160698');
INSERT INTO `django_migrations` VALUES (129,'documents','1051_alter_correspondent_owner_alter_document_owner_and_more','2026-12-26 10:59:54.167726');
INSERT INTO `django_migrations` VALUES (130,'documents','1052_document_transaction_id','2026-12-26 10:59:54.173507');
INSERT INTO `django_migrations` VALUES (131,'documents','1053_document_page_count','2026-12-26 10:59:54.180653');
INSERT INTO `django_migrations` VALUES (132,'documents','1054_customfieldinstance_value_monetary_amount_and_more','2026-12-26 10:59:54.184316');
INSERT INTO `django_migrations` VALUES (133,'documents','1055_alter_storagepath_path','2026-12-26 10:59:54.190632');
INSERT INTO `django_migrations` VALUES (134,'documents','1056_customfieldinstance_deleted_at_and_more','2026-12-26 10:59:54.195741');
INSERT INTO `django_migrations` VALUES (135,'documents','1057_paperlesstask_owner','2026-12-26 10:59:54.200420');
INSERT INTO `django_migrations` VALUES (136,'documents','1058_workflowtrigger_schedule_date_custom_field_and_more','2026-12-26 10:59:54.289361');
INSERT INTO `django_migrations` VALUES (137,'documents','1059_workflowactionemail_workflowactionwebhook_and_more','2026-12-26 10:59:54.298247');
INSERT INTO `django_migrations` VALUES (138,'documents','1060_alter_customfieldinstance_value_select','2026-12-26 10:59:54.306797');
INSERT INTO `django_migrations` VALUES (139,'documents','1061_workflowactionwebhook_as_json','2026-12-26 10:59:54.313801');
INSERT INTO `django_migrations` VALUES (140,'documents','1062_alter_savedviewfilterrule_rule_type','2026-12-26 10:59:54.318259');
INSERT INTO `django_migrations` VALUES (141,'documents','1063_paperlesstask_type_alter_paperlesstask_task_name_and_more','2026-12-26 10:59:54.325385');
INSERT INTO `django_migrations` VALUES (142,'documents','1064_delete_log','2026-12-26 10:59:54.331305');
INSERT INTO `django_migrations` VALUES (143,'documents','1065_workflowaction_assign_custom_fields_values','2026-12-26 10:59:54.337455');
INSERT INTO `django_migrations` VALUES (144,'documents','1066_alter_workflowtrigger_schedule_offset_days','2026-12-26 10:59:54.340895');
INSERT INTO `django_migrations` VALUES (145,'documents','1067_alter_document_created','2026-12-26 10:59:54.346137');
INSERT INTO `django_migrations` VALUES (146,'documents','1068_alter_document_created','2026-12-26 10:59:54.349064');
INSERT INTO `django_migrations` VALUES (147,'documents','1069_workflowtrigger_filter_has_storage_path_and_more','2026-12-26 10:59:54.353391');
INSERT INTO `django_migrations` VALUES (148,'documents','1070_customfieldinstance_value_long_text_and_more','2026-12-26 10:59:54.357452');
INSERT INTO `django_migrations` VALUES (149,'documents','1071_tag_tn_ancestors_count_tag_tn_ancestors_pks_and_more','2026-12-26 10:59:54.360133');
INSERT INTO `django_migrations` VALUES (150,'documents','1072_workflowtrigger_filter_custom_field_query_and_more','2026-12-26 10:59:54.377555');
INSERT INTO `django_migrations` VALUES (151,'documents','1073_migrate_workflow_title_jinja','2026-12-26 10:59:54.382396');
INSERT INTO `django_migrations` VALUES (152,'documents','1074_workflowrun_deleted_at_workflowrun_restored_at_and_more','2026-12-26 10:59:54.386274');
INSERT INTO `django_migrations` VALUES (153,'paperless_mail','0001_initial','2026-12-26 11:00:06.007103');
INSERT INTO `django_migrations` VALUES (154,'paperless_mail','0001_initial_squashed_0009_mailrule_assign_tags','2026-12-26 11:00:06.012277');
INSERT INTO `django_migrations` VALUES (155,'paperless_mail','0002_auto_20201117_1334','2026-12-26 11:00:06.029218');
INSERT INTO `django_migrations` VALUES (156,'paperless_mail','0003_auto_20201118_1940','2026-12-26 11:00:06.035524');
INSERT INTO `django_migrations` VALUES (157,'paperless_mail','0004_mailrule_order','2026-12-26 11:00:06.119625');
INSERT INTO `django_migrations` VALUES (158,'paperless_mail','0005_help_texts','2026-12-26 11:00:06.130328');
INSERT INTO `django_migrations` VALUES (159,'paperless_mail','0006_auto_20210101_2340','2026-12-26 11:00:06.139077');
INSERT INTO `django_migrations` VALUES (160,'paperless_mail','0007_auto_20210106_0138','2026-12-26 11:00:06.150513');
INSERT INTO `django_migrations` VALUES (161,'paperless_mail','0008_auto_20210516_0940','2026-12-26 11:00:06.159613');
INSERT INTO `django_migrations` VALUES (162,'paperless_mail','0009_alter_mailrule_action_alter_mailrule_folder','2026-12-26 11:00:06.167197');
INSERT INTO `django_migrations` VALUES (163,'paperless_mail','0009_mailrule_assign_tags','2026-12-26 11:00:06.172686');
INSERT INTO `django_migrations` VALUES (164,'paperless_mail','0010_auto_20220311_1602','2026-12-26 11:00:06.178343');
INSERT INTO `django_migrations` VALUES (165,'paperless_mail','0011_remove_mailrule_assign_tag','2026-12-26 11:00:06.181532');
INSERT INTO `django_migrations` VALUES (166,'paperless_mail','0011_remove_mailrule_assign_tag_squashed_0024_alter_mailrule_name_and_more','2026-12-26 11:00:06.185715');
INSERT INTO `django_migrations` VALUES (167,'paperless_mail','0012_alter_mailrule_assign_tags','2026-12-26 11:00:06.189296');
INSERT INTO `django_migrations` VALUES (168,'paperless_mail','0013_merge_20220412_1051','2026-12-26 11:00:06.194237');
INSERT INTO `django_migrations` VALUES (169,'paperless_mail','0014_alter_mailrule_action','2026-12-26 11:00:06.203377');
INSERT INTO `django_migrations` VALUES (170,'paperless_mail','0015_alter_mailrule_action','2026-12-26 11:00:06.315742');
INSERT INTO `django_migrations` VALUES (171,'paperless_mail','0016_mailrule_consumption_scope','2026-12-26 11:00:06.330182');
INSERT INTO `django_migrations` VALUES (172,'paperless_mail','0017_mailaccount_owner_mailrule_owner','2026-12-26 11:00:06.345820');
INSERT INTO `django_migrations` VALUES (173,'paperless_mail','0018_processedmail','2026-12-26 11:00:06.359231');
INSERT INTO `django_migrations` VALUES (174,'paperless_mail','0019_mailrule_filter_to','2026-12-26 11:00:06.366000');
INSERT INTO `django_migrations` VALUES (175,'paperless_mail','0020_mailaccount_is_token','2026-12-26 11:00:06.373482');
INSERT INTO `django_migrations` VALUES (176,'paperless_mail','0021_alter_mailaccount_password','2026-12-26 11:00:06.378381');
INSERT INTO `django_migrations` VALUES (177,'paperless_mail','0022_mailrule_assign_owner_from_rule_and_more','2026-12-26 11:00:06.382223');
INSERT INTO `django_migrations` VALUES (178,'paperless_mail','0023_remove_mailrule_filter_attachment_filename_and_more','2026-12-26 11:00:06.387924');
INSERT INTO `django_migrations` VALUES (179,'paperless_mail','0024_alter_mailrule_name_and_more','2026-12-26 11:00:06.392914');
INSERT INTO `django_migrations` VALUES (180,'paperless_mail','0025_alter_mailaccount_owner_alter_mailrule_owner_and_more','2026-12-26 11:00:06.396381');
INSERT INTO `django_migrations` VALUES (181,'paperless_mail','0026_mailrule_enabled','2026-12-26 11:00:06.499599');
INSERT INTO `django_migrations` VALUES (182,'paperless_mail','0027_mailaccount_expiration_mailaccount_account_type_and_more','2026-12-26 11:00:06.506137');
INSERT INTO `django_migrations` VALUES (183,'paperless_mail','0028_alter_mailaccount_password_and_more','2026-12-26 11:00:06.519322');
INSERT INTO `django_migrations` VALUES (184,'paperless_mail','0029_mailrule_pdf_layout','2026-12-26 11:00:06.532915');
INSERT INTO `django_migrations` VALUES (185,'documents','1075_workflowaction_order','2026-12-26 11:00:10.970219');
INSERT INTO `django_migrations` VALUES (186,'documents','0003_remove_document_storage_type','2026-12-26 11:00:11.636997');
INSERT INTO `django_migrations` VALUES (187,'documents','0004_workflowtrigger_filter_has_any_correspondents_and_more','2026-12-26 11:00:16.661515');
INSERT INTO `django_migrations` VALUES (188,'documents','0005_alter_document_checksum_unique','2026-12-26 11:00:17.449379');
INSERT INTO `django_migrations` VALUES (189,'documents','0006_document_content_length','2026-12-26 11:00:33.099513');
INSERT INTO `django_migrations` VALUES (190,'documents','0007_sharelinkbundle','2026-12-26 11:00:34.237407');
INSERT INTO `django_migrations` VALUES (191,'documents','0008_workflowaction_passwords_alter_workflowaction_type','2026-12-26 11:00:34.474200');
INSERT INTO `django_migrations` VALUES (192,'documents','0009_alter_document_content_length','2026-12-26 11:00:34.551810');
INSERT INTO `django_migrations` VALUES (193,'documents','0010_optimize_integer_field_sizes','2026-12-26 11:00:39.350595');
INSERT INTO `django_migrations` VALUES (194,'documents','0011_alter_workflowaction_type','2026-12-26 11:00:39.452237');
INSERT INTO `django_migrations` VALUES (195,'documents','0012_document_root_document','2026-12-26 11:00:40.382300');
INSERT INTO `django_migrations` VALUES (196,'documents','0013_alter_paperlesstask_task_name','2026-12-26 11:00:40.453480');
INSERT INTO `django_migrations` VALUES (197,'documents','0014_savedview_visibility_to_ui_settings','2026-12-26 11:00:41.269745');
INSERT INTO `django_migrations` VALUES (198,'documents','0015_document_version_index_and_more','2026-12-26 11:00:42.639741');
INSERT INTO `django_migrations` VALUES (199,'documents','0016_sha256_checksums','2026-12-26 11:00:43.871009');
INSERT INTO `django_migrations` VALUES (200,'documents','0017_migrate_fulltext_query_field_prefixes','2026-12-26 11:00:44.003614');
INSERT INTO `django_migrations` VALUES (201,'documents','0018_saved_view_simple_search_rules','2026-12-26 11:00:44.101743');
INSERT INTO `django_migrations` VALUES (202,'documents','0019_task_system_redesign','2026-12-26 11:00:46.149268');
INSERT INTO `django_migrations` VALUES (203,'documents','0020_drop_celery_results','2026-12-26 11:00:46.302034');
INSERT INTO `django_migrations` VALUES (204,'documents','0021_widen_workflow_integer_fields','2026-12-26 11:00:46.607313');
INSERT INTO `django_migrations` VALUES (205,'documents','0022_add_perf_indexes','2026-12-26 11:00:49.234720');
INSERT INTO `django_migrations` VALUES (206,'documents','0023_savedview_icon','2026-12-26 11:00:49.509261');
INSERT INTO `django_migrations` VALUES (207,'documents','0024_alter_workflowaction_type','2026-12-26 11:00:49.629162');
INSERT INTO `django_migrations` VALUES (208,'documents','0025_workflowaction_apply_ai_suggestions','2026-12-26 11:00:50.746162');
INSERT INTO `django_migrations` VALUES (209,'documents','0026_alter_document_archive_checksum_and_more','2026-12-26 11:00:51.626565');
INSERT INTO `django_migrations` VALUES (210,'documents','0027_documentbarcode','2026-12-26 11:00:52.496833');
INSERT INTO `django_migrations` VALUES (211,'documents','0028_replace_tag_tree_fields','2026-12-26 11:00:56.209435');
INSERT INTO `django_migrations` VALUES (212,'documents','0029_alter_workflowrun_type_alter_workflowtrigger_type','2026-12-26 11:00:56.399411');
INSERT INTO `django_migrations` VALUES (213,'documents','0030_note_format','2026-12-26 11:00:56.795927');
INSERT INTO `django_migrations` VALUES (214,'documents','0031_ocrtemplate_ocrtemplatezone','2026-12-26 11:00:58.986113');
INSERT INTO `django_migrations` VALUES (215,'guardian','0001_initial','2026-12-26 11:01:01.981309');
INSERT INTO `django_migrations` VALUES (216,'guardian','0002_generic_permissions_index','2026-12-26 11:01:02.523172');
INSERT INTO `django_migrations` VALUES (217,'guardian','0003_remove_groupobjectpermission_guardian_gr_content_ae6aec_idx_and_more','2026-12-26 11:01:04.086523');
INSERT INTO `django_migrations` VALUES (218,'mfa','0001_initial','2026-12-26 11:01:05.036698');
INSERT INTO `django_migrations` VALUES (219,'mfa','0002_authenticator_timestamps','2026-12-26 11:01:05.632330');
INSERT INTO `django_migrations` VALUES (220,'mfa','0003_authenticator_type_uniq','2026-12-26 11:01:06.057670');
INSERT INTO `django_migrations` VALUES (221,'paperless','0001_initial','2026-12-26 11:01:06.297473');
INSERT INTO `django_migrations` VALUES (222,'paperless','0002_applicationconfiguration_app_logo_and_more','2026-12-26 11:01:06.583338');
INSERT INTO `django_migrations` VALUES (223,'paperless','0003_alter_applicationconfiguration_max_image_pixels','2026-12-26 11:01:06.592273');
INSERT INTO `django_migrations` VALUES (224,'paperless','0004_applicationconfiguration_barcode_asn_prefix_and_more','2026-12-26 11:01:09.118660');
INSERT INTO `django_migrations` VALUES (225,'paperless','0005_applicationconfiguration_ai_enabled_and_more','2026-12-26 11:01:10.568425');
INSERT INTO `django_migrations` VALUES (226,'paperless','0006_applicationconfiguration_barcode_tag_split','2026-12-26 11:01:10.774412');
INSERT INTO `django_migrations` VALUES (227,'paperless','0007_optimize_integer_field_sizes','2026-12-26 11:01:21.892910');
INSERT INTO `django_migrations` VALUES (228,'paperless','0008_replace_skip_archive_file','2026-12-26 11:01:22.335373');
INSERT INTO `django_migrations` VALUES (229,'paperless','0009_alter_applicationconfiguration_options','2026-12-26 11:01:22.346206');
INSERT INTO `django_migrations` VALUES (230,'paperless','0010_alter_applicationconfiguration_llm_embedding_backend','2026-12-26 11:01:22.512087');
INSERT INTO `django_migrations` VALUES (231,'paperless','0011_applicationconfiguration_llm_embedding_chunk_size','2026-12-26 11:01:22.867302');
INSERT INTO `django_migrations` VALUES (232,'paperless','0012_applicationconfiguration_llm_output_language','2026-12-26 11:01:22.977455');
INSERT INTO `django_migrations` VALUES (233,'paperless','0013_applicationconfiguration_llm_request_timeout','2026-12-26 11:01:23.136336');
INSERT INTO `django_migrations` VALUES (234,'paperless','0014_applicationconfiguration_remote_ocr_api_key_and_more','2026-12-26 11:01:23.711338');
INSERT INTO `django_migrations` VALUES (235,'paperless','0015_applicationconfiguration_remote_ocr_mode','2026-12-26 11:01:23.861188');
INSERT INTO `django_migrations` VALUES (236,'paperless','0016_alter_applicationconfiguration_ai_enabled','2026-12-26 11:01:23.960557');
INSERT INTO `django_migrations` VALUES (237,'paperless','0017_applicationconfiguration_llm_embedding_api_key','2026-12-26 11:01:24.090917');
INSERT INTO `django_migrations` VALUES (238,'paperless','0018_applicationconfiguration_barcode_store_values','2026-12-26 11:01:24.213934');
INSERT INTO `django_migrations` VALUES (239,'paperless_mail','0002_optimize_integer_field_sizes','2026-12-26 11:01:29.281228');
INSERT INTO `django_migrations` VALUES (240,'paperless_mail','0003_mailrule_stop_processing','2026-12-26 11:01:29.667032');
INSERT INTO `django_migrations` VALUES (241,'paperless_mail','0004_processedmail_uid_validity','2026-12-26 11:01:29.845835');
INSERT INTO `django_migrations` VALUES (242,'sessions','0001_initial','2026-12-26 11:01:30.165682');
INSERT INTO `django_migrations` VALUES (243,'socialaccount','0001_initial','2026-12-26 11:01:31.753416');
INSERT INTO `django_migrations` VALUES (244,'socialaccount','0002_token_max_lengths','2026-12-26 11:01:32.511504');
INSERT INTO `django_migrations` VALUES (245,'socialaccount','0003_extra_data_default_dict','2026-12-26 11:01:32.563782');
INSERT INTO `django_migrations` VALUES (246,'socialaccount','0004_app_provider_id_settings','2026-12-26 11:01:33.425298');
INSERT INTO `django_migrations` VALUES (247,'socialaccount','0005_socialtoken_nullable_app','2026-12-26 11:01:34.341950');
INSERT INTO `django_migrations` VALUES (248,'socialaccount','0006_alter_socialaccount_extra_data','2026-12-26 11:01:34.640261');
INSERT INTO `django_migrations` VALUES (249,'documents','0002_squashed','2026-12-26 11:01:34.649091');
INSERT INTO `django_migrations` VALUES (250,'documents','0001_squashed','2026-12-26 11:01:34.660566');
INSERT INTO `django_migrations` VALUES (251,'paperless_mail','0001_squashed','2026-12-26 11:01:34.667534');
CREATE TABLE `documents_correspondent` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(128) NOT NULL,
  `match` varchar(256) NOT NULL,
  `matching_algorithm` smallint(5) unsigned NOT NULL,
  `is_insensitive` tinyint(1) NOT NULL,
  `owner_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_correspondent_unique_name_owner` (`name`,`owner_id`),
  KEY `documents_correspondent_owner_id_078f7f8a_fk_auth_user_id` (`owner_id`),
  CONSTRAINT `documents_correspondent_owner_id_078f7f8a_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_correspondent` VALUES (1,'Äcme & Söhne','acme',1,1,NULL);
INSERT INTO `documents_correspondent` VALUES (2,'City Hall','',1,1,2);
CREATE TABLE `documents_customfield` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `created` datetime(6) NOT NULL,
  `name` varchar(128) NOT NULL,
  `data_type` varchar(50) NOT NULL,
  `extra_data` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`extra_data`)),
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_customfield_unique_name` (`name`),
  KEY `documents_customfield_created_501ef047` (`created`)
) ENGINE=InnoDB AUTO_INCREMENT=11 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_customfield` VALUES (1,'2026-12-26 11:02:53.518463','A string','string',NULL);
INSERT INTO `documents_customfield` VALUES (2,'2026-12-26 11:02:53.854533','A longtext','longtext',NULL);
INSERT INTO `documents_customfield` VALUES (3,'2026-12-26 11:02:54.179525','A url','url',NULL);
INSERT INTO `documents_customfield` VALUES (4,'2026-12-26 11:02:54.498257','A date','date',NULL);
INSERT INTO `documents_customfield` VALUES (5,'2026-12-26 11:02:54.881133','A boolean','boolean',NULL);
INSERT INTO `documents_customfield` VALUES (6,'2026-12-26 11:02:55.212376','A integer','integer',NULL);
INSERT INTO `documents_customfield` VALUES (7,'2026-12-26 11:02:55.597142','A float','float',NULL);
INSERT INTO `documents_customfield` VALUES (8,'2026-12-26 11:02:55.914075','A documentlink','documentlink',NULL);
INSERT INTO `documents_customfield` VALUES (9,'2026-12-26 11:02:56.250017','Amount','monetary','{\"default_currency\": \"EUR\"}');
INSERT INTO `documents_customfield` VALUES (10,'2026-12-26 11:02:58.816190','State','select','{\"select_options\": [{\"label\": \"Paid\", \"id\": \"aaaaaaaaaaaaaaaa\"}, {\"label\": \"\\u00d6pen\", \"id\": \"sJa5lVQWOeyD4dbf\"}]}');
CREATE TABLE `documents_customfieldinstance` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `deleted_at` datetime(6) DEFAULT NULL,
  `restored_at` datetime(6) DEFAULT NULL,
  `transaction_id` uuid DEFAULT NULL,
  `created` datetime(6) NOT NULL,
  `value_text` varchar(128) DEFAULT NULL,
  `value_bool` tinyint(1) DEFAULT NULL,
  `value_url` varchar(200) DEFAULT NULL,
  `value_date` date DEFAULT NULL,
  `value_int` int(11) DEFAULT NULL,
  `value_float` double DEFAULT NULL,
  `value_monetary` varchar(128) DEFAULT NULL,
  `value_monetary_amount` decimal(65,2) GENERATED ALWAYS AS (case when `value_monetary` regexp cast('^\\d+' as char charset binary) then cast(substr(`value_monetary`,1) as decimal(65,2)) else cast(substr(`value_monetary`,4) as decimal(65,2)) end) STORED,
  `value_document_ids` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`value_document_ids`)),
  `value_select` varchar(16) DEFAULT NULL,
  `value_long_text` longtext DEFAULT NULL,
  `field_id` int(11) NOT NULL,
  `document_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_customfieldinstance_unique_document_field` (`document_id`,`field_id`),
  KEY `documents_customfieldinstance_created_75f17f1d` (`created`),
  KEY `documents_c_field_i_30b51d_idx` (`field_id`,`value_date`),
  KEY `documents_c_field_i_d25ab0_idx` (`field_id`,`value_int`),
  KEY `documents_c_field_i_c35174_idx` (`field_id`,`value_float`),
  KEY `documents_c_field_i_53ce4e_idx` (`field_id`,`value_monetary_amount`),
  CONSTRAINT `documents_customfiel_document_id_610a968e_fk_documents` FOREIGN KEY (`document_id`) REFERENCES `documents_document` (`id`),
  CONSTRAINT `documents_customfiel_field_id_6c59e32f_fk_documents` FOREIGN KEY (`field_id`) REFERENCES `documents_customfield` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=24 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_customfieldinstance` VALUES (1,NULL,NULL,NULL,'2026-12-26 11:04:25.383610','by workflow',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,1,5);
INSERT INTO `documents_customfieldinstance` VALUES (2,NULL,NULL,NULL,'2026-12-26 11:04:25.400171',NULL,NULL,NULL,NULL,7,NULL,NULL,NULL,NULL,NULL,NULL,6,5);
INSERT INTO `documents_customfieldinstance` VALUES (3,NULL,NULL,NULL,'2026-12-26 11:04:41.072188','Text ü',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,1,1);
INSERT INTO `documents_customfieldinstance` VALUES (4,NULL,NULL,NULL,'2026-12-26 11:04:41.088689',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'Line 1\nLine 2',2,1);
INSERT INTO `documents_customfieldinstance` VALUES (5,NULL,NULL,NULL,'2026-12-26 11:04:41.108307',NULL,NULL,'https://example.test/a?b=c',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,3,1);
INSERT INTO `documents_customfieldinstance` VALUES (6,NULL,NULL,NULL,'2026-12-26 11:04:41.146042',NULL,NULL,NULL,'2024-02-29',NULL,NULL,NULL,NULL,NULL,NULL,NULL,4,1);
INSERT INTO `documents_customfieldinstance` VALUES (7,NULL,NULL,NULL,'2026-12-26 11:04:41.165301',NULL,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,5,1);
INSERT INTO `documents_customfieldinstance` VALUES (8,NULL,NULL,NULL,'2026-12-26 11:04:41.180752',NULL,NULL,NULL,NULL,-5,NULL,NULL,NULL,NULL,NULL,NULL,6,1);
INSERT INTO `documents_customfieldinstance` VALUES (9,NULL,NULL,NULL,'2026-12-26 11:04:41.201195',NULL,NULL,NULL,NULL,NULL,1.5,NULL,NULL,NULL,NULL,NULL,7,1);
INSERT INTO `documents_customfieldinstance` VALUES (10,NULL,NULL,NULL,'2026-12-26 11:04:41.223639',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'[1]',NULL,NULL,8,2);
INSERT INTO `documents_customfieldinstance` VALUES (11,NULL,NULL,NULL,'2026-12-26 11:04:41.223716',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'[1]',NULL,NULL,8,3);
INSERT INTO `documents_customfieldinstance` VALUES (12,NULL,NULL,NULL,'2026-12-26 11:04:41.234728',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'[2, 3]',NULL,NULL,8,1);
INSERT INTO `documents_customfieldinstance` VALUES (13,NULL,NULL,NULL,'2026-12-26 11:04:41.250213',NULL,NULL,NULL,NULL,NULL,NULL,'USD-12.50',-12.50,NULL,NULL,NULL,9,1);
INSERT INTO `documents_customfieldinstance` VALUES (14,NULL,NULL,NULL,'2026-12-26 11:04:41.268559',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'sJa5lVQWOeyD4dbf',NULL,10,1);
INSERT INTO `documents_customfieldinstance` VALUES (15,NULL,NULL,NULL,'2026-12-26 11:04:42.171511',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,1,4);
INSERT INTO `documents_customfieldinstance` VALUES (16,NULL,NULL,NULL,'2026-12-26 11:04:42.182660',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,2,4);
INSERT INTO `documents_customfieldinstance` VALUES (17,NULL,NULL,NULL,'2026-12-26 11:04:42.194782',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,3,4);
INSERT INTO `documents_customfieldinstance` VALUES (18,NULL,NULL,NULL,'2026-12-26 11:04:42.205270',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,4,4);
INSERT INTO `documents_customfieldinstance` VALUES (19,NULL,NULL,NULL,'2026-12-26 11:04:42.216916',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,5,4);
INSERT INTO `documents_customfieldinstance` VALUES (20,NULL,NULL,NULL,'2026-12-26 11:04:42.226397',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,6,4);
INSERT INTO `documents_customfieldinstance` VALUES (21,NULL,NULL,NULL,'2026-12-26 11:04:42.239397',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,7,4);
INSERT INTO `documents_customfieldinstance` VALUES (22,NULL,NULL,NULL,'2026-12-26 11:04:42.257846',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,9,4);
INSERT INTO `documents_customfieldinstance` VALUES (23,NULL,NULL,NULL,'2026-12-26 11:04:42.270775',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,10,4);
CREATE TABLE `documents_document` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `deleted_at` datetime(6) DEFAULT NULL,
  `restored_at` datetime(6) DEFAULT NULL,
  `transaction_id` uuid DEFAULT NULL,
  `title` varchar(128) NOT NULL,
  `content` longtext NOT NULL,
  `mime_type` varchar(256) NOT NULL,
  `checksum` varchar(64) NOT NULL,
  `archive_checksum` varchar(64) DEFAULT NULL,
  `page_count` int(10) unsigned DEFAULT NULL CHECK (`page_count` >= 0),
  `created` date NOT NULL,
  `modified` datetime(6) NOT NULL,
  `added` datetime(6) NOT NULL,
  `filename` varchar(1024) DEFAULT NULL,
  `archive_filename` varchar(1024) DEFAULT NULL,
  `original_filename` varchar(1024) DEFAULT NULL,
  `archive_serial_number` int(10) unsigned DEFAULT NULL CHECK (`archive_serial_number` >= 0),
  `correspondent_id` int(11) DEFAULT NULL,
  `document_type_id` int(11) DEFAULT NULL,
  `storage_path_id` int(11) DEFAULT NULL,
  `owner_id` int(11) DEFAULT NULL,
  `content_length` int(10) unsigned GENERATED ALWAYS AS (char_length(`content`)) STORED,
  `root_document_id` int(11) DEFAULT NULL,
  `version_label` varchar(64) DEFAULT NULL,
  `version_index` int(10) unsigned DEFAULT NULL CHECK (`version_index` >= 0),
  PRIMARY KEY (`id`),
  UNIQUE KEY `archive_serial_number` (`archive_serial_number`),
  UNIQUE KEY `filename` (`filename`) USING HASH,
  UNIQUE KEY `archive_filename` (`archive_filename`) USING HASH,
  KEY `documents_document_correspondent_id_6164eb0c_fk_documents` (`correspondent_id`),
  KEY `documents_document_document_type_id_1f88b50c_fk_documents` (`document_type_id`),
  KEY `documents_document_storage_path_id_07d27bdb_fk_documents` (`storage_path_id`),
  KEY `documents_document_title_6b08e02a` (`title`),
  KEY `documents_document_created_bedd0818` (`created`),
  KEY `documents_document_modified_2eae15bc` (`modified`),
  KEY `documents_document_added_28cfa360` (`added`),
  KEY `documents_document_root_document_id_78094bf2_fk_documents` (`root_document_id`),
  KEY `documents_document_version_index_febcbe7b` (`version_index`),
  KEY `documents_document_checksum_75209391` (`checksum`),
  KEY `documents_document_page_count_a5279e92` (`page_count`),
  KEY `documents_d_owner_i_ec6ab3_idx` (`owner_id`,`created`),
  KEY `documents_document_archive_checksum_cb3e0ec8` (`archive_checksum`),
  CONSTRAINT `documents_document_correspondent_id_6164eb0c_fk_documents` FOREIGN KEY (`correspondent_id`) REFERENCES `documents_correspondent` (`id`),
  CONSTRAINT `documents_document_document_type_id_1f88b50c_fk_documents` FOREIGN KEY (`document_type_id`) REFERENCES `documents_documenttype` (`id`),
  CONSTRAINT `documents_document_owner_id_04d2b723_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`),
  CONSTRAINT `documents_document_root_document_id_78094bf2_fk_documents` FOREIGN KEY (`root_document_id`) REFERENCES `documents_document` (`id`),
  CONSTRAINT `documents_document_storage_path_id_07d27bdb_fk_documents` FOREIGN KEY (`storage_path_id`) REFERENCES `documents_storagepath` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=12 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_document` VALUES (1,NULL,NULL,NULL,'Kontoauszug März 2024','Bank statement of the year\nSecond page','application/pdf','78fbed168b2d7c21e36d981908e71d075dad92eb29c0e56907b9aceb43cb925d','5a133dd5ee8ee8ee1160985f6000efff61dccc0bcd161010abaeb171dd79acb2',2,'2024-03-31','2026-12-26 11:05:23.870817','2026-12-26 11:03:39.259635','2024/Kontoauszug März 2024.pdf','2024/Kontoauszug März 2024.pdf','Kontoauszug März.pdf',41,1,2,NULL,2,38,NULL,NULL,NULL);
INSERT INTO `documents_document` VALUES (2,NULL,NULL,NULL,'Picture','','image/png','939f93fde078fd9aaa639d1fd2778dc7fedd2cc72200e92812d514720b610b41','1164a7108aeb81aa1019711b920a31a86494a66bea9320ea682529e90b2f5530',NULL,'2023-05-05','2026-12-26 11:04:43.222591','2026-12-26 11:03:57.608576','archive/none/Picture.png','archive/none/Picture.pdf','photo.png',NULL,NULL,NULL,1,3,0,NULL,NULL,NULL);
INSERT INTO `documents_document` VALUES (3,NULL,NULL,NULL,'A text','Größe: 5 m²\n','text/plain','6494bfb73b5d8f1ea938e72b0177d753571455e815133b0cced5ef1edf58dc63',NULL,NULL,'1999-12-31','2026-12-26 11:04:41.228472','2026-12-26 11:04:00.145914','1999/A text.txt',NULL,'note.txt',NULL,NULL,NULL,NULL,3,12,NULL,NULL,NULL);
INSERT INTO `documents_document` VALUES (4,NULL,NULL,NULL,'Kontoauszug März','Bank statement of the year\nSecond page','application/pdf','78fbed168b2d7c21e36d981908e71d075dad92eb29c0e56907b9aceb43cb925d','3a850862711de872fbee820efc8eae645d4b1ab49e869c2ccfe8256f48ee49c8',2,'2024-04-30','2026-12-26 11:04:42.158619','2026-12-26 11:04:19.947678','2024/Kontoauszug März_01.pdf','2024/Kontoauszug März_01.pdf','copy.pdf',NULL,NULL,NULL,NULL,2,38,NULL,NULL,NULL);
INSERT INTO `documents_document` VALUES (5,NULL,NULL,NULL,' by workflow','workflow','text/plain','da7f739f627198465eeab537a6f7a435dc4a0c332f9e4a8462293eb3f4ab7ee0',NULL,NULL,'2026-12-26','2026-12-26 11:04:25.871116','2026-12-26 11:04:25.145582','archive/Äcme & Söhne/by workflow.txt',NULL,'for the workflow.txt',NULL,1,1,1,3,8,NULL,NULL,NULL);
INSERT INTO `documents_document` VALUES (6,'2026-12-26 11:05:27.962291',NULL,'c44e8918-2da9-467b-a2af-021643e7b497','In the trash','in the trash','text/plain','ceabf4582935c3aaeb3e18e83a38d75bcee75db96d3d8f5dd4bc3cf24b618bd7',NULL,NULL,'2026-12-26','2026-12-26 11:05:27.104983','2026-12-26 11:04:30.529510','2026/In the trash.txt',NULL,'trash.txt',77,NULL,NULL,NULL,2,12,NULL,NULL,NULL);
INSERT INTO `documents_document` VALUES (8,NULL,NULL,NULL,'Kontoauszug März 2024','Version 1 of the text','application/pdf','9f1750fc65f4a6a8cf12af676b04e365504a7519f07bab027f3b989a02af5d52','9eee42da77e40cbc6d40bca249882a1ee2e0357536e47b04925859d1c26f31ce',1,'2024-03-31','2026-12-26 11:04:58.762912','2026-12-26 11:04:58.253536','2024/Kontoauszug März 2024_v2.pdf','2024/Kontoauszug März 2024_v2.pdf','v1.pdf',NULL,NULL,NULL,NULL,2,21,1,'Version 1',1);
INSERT INTO `documents_document` VALUES (9,'2026-12-26 11:05:22.300640',NULL,'0e30f981-ef84-43f4-9c78-1daba08b4756','Kontoauszug März 2024','Version 2 of the text\nVersion 2 of the text','application/pdf','4b2bac5fe01dcebb3e1468fd6de6cb347474d21b7a517556dbeff1a049e2945f','7b0f84e3cf7063c78ad8805562622139f790668fb728ad31abbcb09ca28c60bd',2,'2024-03-31','2026-12-26 11:05:14.207393','2026-12-26 11:05:14.024474','2024/Kontoauszug März 2024_v3.pdf','2024/Kontoauszug März 2024_v3.pdf','v2.pdf',NULL,NULL,NULL,NULL,2,43,1,'Version 2',2);
INSERT INTO `documents_document` VALUES (10,NULL,NULL,NULL,'Kontoauszug März 2024','Version 3 of the text\nVersion 3 of the text\nVersion 3 of the text','application/pdf','d1191053a3615ade6dedbba8d41642e5dcff528948e7be55b886f11a79d4dcbb',NULL,3,'2024-03-31','2026-12-26 11:05:21.509520','2026-12-26 11:05:21.299649','2024/Kontoauszug März 2024_v4.pdf',NULL,'v3.pdf',NULL,NULL,NULL,NULL,2,65,1,NULL,3);
INSERT INTO `documents_document` VALUES (11,NULL,NULL,NULL,'Invoice 1','First mail','text/plain','27ebde0075cd69dc659c50497acbdac6971177bdffe23e0172db6e32ebc695a9',NULL,NULL,'2026-12-26','2026-12-26 11:05:38.260399','2026-12-26 11:05:37.864745','2026/Invoice 1.txt',NULL,'mail.txt',NULL,2,2,NULL,2,10,NULL,NULL,NULL);
CREATE TABLE `documents_document_tags` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `document_id` int(11) NOT NULL,
  `tag_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_document_tags_document_id_tag_id_07e90502_uniq` (`document_id`,`tag_id`),
  KEY `documents_document_tags_tag_id_4f4a71e9_fk_documents_tag_id` (`tag_id`),
  CONSTRAINT `documents_document_t_document_id_006f35a8_fk_documents` FOREIGN KEY (`document_id`) REFERENCES `documents_document` (`id`),
  CONSTRAINT `documents_document_tags_tag_id_4f4a71e9_fk_documents_tag_id` FOREIGN KEY (`tag_id`) REFERENCES `documents_tag` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=16 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_document_tags` VALUES (3,1,1);
INSERT INTO `documents_document_tags` VALUES (1,1,2);
INSERT INTO `documents_document_tags` VALUES (2,1,4);
INSERT INTO `documents_document_tags` VALUES (4,2,1);
INSERT INTO `documents_document_tags` VALUES (5,4,1);
INSERT INTO `documents_document_tags` VALUES (6,4,2);
INSERT INTO `documents_document_tags` VALUES (8,5,2);
INSERT INTO `documents_document_tags` VALUES (9,6,1);
INSERT INTO `documents_document_tags` VALUES (11,8,1);
INSERT INTO `documents_document_tags` VALUES (12,9,1);
INSERT INTO `documents_document_tags` VALUES (13,10,1);
INSERT INTO `documents_document_tags` VALUES (15,11,1);
INSERT INTO `documents_document_tags` VALUES (14,11,2);
CREATE TABLE `documents_documentbarcode` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `page` int(10) unsigned NOT NULL CHECK (`page` >= 0),
  `value` longtext NOT NULL,
  `format` varchar(32) NOT NULL,
  `document_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  KEY `documents_documentba_document_id_c0313d5b_fk_documents` (`document_id`),
  CONSTRAINT `documents_documentba_document_id_c0313d5b_fk_documents` FOREIGN KEY (`document_id`) REFERENCES `documents_document` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_documentbarcode` VALUES (1,1,'PAPER12','Code39',1);
INSERT INTO `documents_documentbarcode` VALUES (2,1,'PAPER12','Code39',4);
CREATE TABLE `documents_documenttype` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(128) NOT NULL,
  `match` varchar(256) NOT NULL,
  `matching_algorithm` smallint(5) unsigned NOT NULL,
  `is_insensitive` tinyint(1) NOT NULL,
  `owner_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_documenttype_unique_name_owner` (`name`,`owner_id`),
  KEY `documents_documenttype_owner_id_a19f201d_fk_auth_user_id` (`owner_id`),
  CONSTRAINT `documents_documenttype_owner_id_a19f201d_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_documenttype` VALUES (1,'Invoice','',1,1,NULL);
INSERT INTO `documents_documenttype` VALUES (2,'Letter','',1,1,3);
CREATE TABLE `documents_note` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `deleted_at` datetime(6) DEFAULT NULL,
  `restored_at` datetime(6) DEFAULT NULL,
  `transaction_id` uuid DEFAULT NULL,
  `note` longtext NOT NULL,
  `created` datetime(6) NOT NULL,
  `document_id` int(11) DEFAULT NULL,
  `user_id` int(11) DEFAULT NULL,
  `format` varchar(16) NOT NULL,
  PRIMARY KEY (`id`),
  KEY `documents_note_document_id_ef90a624_fk_documents_document_id` (`document_id`),
  KEY `documents_note_user_id_cab59bae_fk_auth_user_id` (`user_id`),
  KEY `documents_note_created_398ee640` (`created`),
  CONSTRAINT `documents_note_document_id_ef90a624_fk_documents_document_id` FOREIGN KEY (`document_id`) REFERENCES `documents_document` (`id`),
  CONSTRAINT `documents_note_user_id_cab59bae_fk_auth_user_id` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=4 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_note` VALUES (1,NULL,NULL,NULL,'First note 😀','2026-12-26 11:05:23.222642',1,2,'plain');
INSERT INTO `documents_note` VALUES (2,NULL,NULL,NULL,'**bold**','2026-12-26 11:05:23.852795',1,6,'markdown');
INSERT INTO `documents_note` VALUES (3,'2026-12-26 11:05:27.966219',NULL,'c44e8918-2da9-467b-a2af-021643e7b497','On a deleted document','2026-12-26 11:05:27.086109',6,2,'plain');
CREATE TABLE `documents_ocrtemplate` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(128) NOT NULL,
  `match` varchar(256) NOT NULL,
  `matching_algorithm` smallint(5) unsigned NOT NULL CHECK (`matching_algorithm` >= 0),
  `is_insensitive` tinyint(1) NOT NULL,
  `source_width` int(10) unsigned NOT NULL CHECK (`source_width` >= 0),
  `source_height` int(10) unsigned NOT NULL CHECK (`source_height` >= 0),
  `enabled` tinyint(1) NOT NULL,
  `combine_formats` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL CHECK (json_valid(`combine_formats`)),
  `created` datetime(6) NOT NULL,
  `updated` datetime(6) NOT NULL,
  `owner_id` int(11) DEFAULT NULL,
  `sample_document_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_ocrtemplate_unique_name_owner` (`name`,`owner_id`),
  KEY `documents_ocrtemplate_owner_id_389ce9f3_fk_auth_user_id` (`owner_id`),
  KEY `documents_ocrtemplat_sample_document_id_c3c92fb9_fk_documents` (`sample_document_id`),
  KEY `documents_ocrtemplate_created_13d98f69` (`created`),
  CONSTRAINT `documents_ocrtemplat_sample_document_id_c3c92fb9_fk_documents` FOREIGN KEY (`sample_document_id`) REFERENCES `documents_document` (`id`),
  CONSTRAINT `documents_ocrtemplate_owner_id_389ce9f3_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_ocrtemplate` VALUES (1,'Form','invoice',1,1,1240,1754,0,'{\"1\": \"No. {Number}\"}','2026-12-26 11:05:43.223620','2026-12-26 11:05:43.224055',2,2);
CREATE TABLE `documents_ocrtemplatezone` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(128) NOT NULL,
  `target` varchar(20) NOT NULL,
  `page` int(11) DEFAULT NULL,
  `x` int(10) unsigned NOT NULL CHECK (`x` >= 0),
  `y` int(10) unsigned NOT NULL CHECK (`y` >= 0),
  `width` int(10) unsigned NOT NULL CHECK (`width` >= 0),
  `height` int(10) unsigned NOT NULL CHECK (`height` >= 0),
  `zone_source_width` int(10) unsigned DEFAULT NULL CHECK (`zone_source_width` >= 0),
  `zone_source_height` int(10) unsigned DEFAULT NULL CHECK (`zone_source_height` >= 0),
  `ocr_language` varchar(32) NOT NULL,
  `transform` varchar(20) NOT NULL,
  `date_format` varchar(64) NOT NULL,
  `validation_regex` varchar(256) NOT NULL,
  `order` int(10) unsigned NOT NULL CHECK (`order` >= 0),
  `custom_field_id` int(11) DEFAULT NULL,
  `template_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  KEY `documents_ocrtemplat_custom_field_id_c17f16f8_fk_documents` (`custom_field_id`),
  KEY `documents_ocrtemplat_template_id_567380da_fk_documents` (`template_id`),
  CONSTRAINT `documents_ocrtemplat_custom_field_id_c17f16f8_fk_documents` FOREIGN KEY (`custom_field_id`) REFERENCES `documents_customfield` (`id`),
  CONSTRAINT `documents_ocrtemplat_template_id_567380da_fk_documents` FOREIGN KEY (`template_id`) REFERENCES `documents_ocrtemplate` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_ocrtemplatezone` VALUES (1,'Number','custom_field',-1,10,20,300,40,NULL,NULL,'eng','numeric','','^[0-9]+$',2,1,1);
INSERT INTO `documents_ocrtemplatezone` VALUES (2,'Day','created',NULL,0,0,100,50,620,877,'eng','date','%d.%m.%Y','',0,NULL,1);
CREATE TABLE `documents_paperlesstask` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `owner_id` int(11) DEFAULT NULL,
  `task_id` varchar(72) NOT NULL,
  `task_type` varchar(50) NOT NULL,
  `trigger_source` varchar(50) NOT NULL,
  `status` varchar(30) NOT NULL,
  `date_created` datetime(6) NOT NULL,
  `date_started` datetime(6) DEFAULT NULL,
  `date_done` datetime(6) DEFAULT NULL,
  `duration_seconds` double DEFAULT NULL,
  `wait_time_seconds` double DEFAULT NULL,
  `input_data` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL CHECK (json_valid(`input_data`)),
  `result_data` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`result_data`)),
  `acknowledged` tinyint(1) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `task_id` (`task_id`),
  KEY `documents_p_status_8aa687_idx` (`status`,`date_created`),
  KEY `documents_p_task_ty_e4a93f_idx` (`task_type`,`status`),
  KEY `documents_p_owner_i_62c545_idx` (`owner_id`,`acknowledged`,`date_created`),
  KEY `documents_paperlesstask_task_type_8802cd7f` (`task_type`),
  KEY `documents_paperlesstask_trigger_source_71f17c67` (`trigger_source`),
  KEY `documents_paperlesstask_status_6748fa6c` (`status`),
  KEY `documents_paperlesstask_date_created_90b15f1f` (`date_created`),
  KEY `documents_paperlesstask_date_done_d2df1951` (`date_done`),
  KEY `documents_paperlesstask_acknowledged_d75e68ba` (`acknowledged`),
  CONSTRAINT `documents_paperlesstask_owner_id_e4512f84_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=14 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_paperlesstask` VALUES (1,2,'fb061c1d-6f5e-45c2-b13c-e1a27b1b146a','consume_file','api_upload','success','2026-12-26 11:03:09.015701','2026-12-26 11:03:09.046253','2026-12-26 11:03:40.609988',31.563735,0.030552,'{\"filename\": \"Kontoauszug M\\u00e4rz.pdf\", \"mime_type\": \"application/pdf\", \"overrides\": {\"filename\": \"Kontoauszug M\\u00e4rz.pdf\", \"title\": \"Kontoauszug M\\u00e4rz\", \"correspondent_id\": 1, \"document_type_id\": 1, \"tag_ids\": [2, 4], \"created\": \"2024-03-31\", \"asn\": 41, \"owner_id\": 2, \"skip_asn_if_exists\": false, \"remote_ocr\": false}}','{\"document_id\": 1}',1);
INSERT INTO `documents_paperlesstask` VALUES (2,2,'129bf254-1e67-4895-90ed-01964f9d156c','consume_file','api_upload','success','2026-12-26 11:03:41.318038','2026-12-26 11:03:44.256635','2026-12-26 11:03:58.321752',14.065117,2.938597,'{\"filename\": \"photo.png\", \"mime_type\": \"image/png\", \"overrides\": {\"filename\": \"photo.png\", \"title\": \"Picture\", \"storage_path_id\": 1, \"created\": \"2023-05-05\", \"owner_id\": 2, \"skip_asn_if_exists\": false, \"remote_ocr\": false}}','{\"document_id\": 2}',0);
INSERT INTO `documents_paperlesstask` VALUES (3,3,'2e7892ab-f531-4b18-8356-268f33673f63','consume_file','api_upload','success','2026-12-26 11:03:58.924960','2026-12-26 11:03:59.287092','2026-12-26 11:04:00.744822',1.45773,0.362132,'{\"filename\": \"note.txt\", \"mime_type\": \"text/plain\", \"overrides\": {\"filename\": \"note.txt\", \"title\": \"A text\", \"created\": \"1999-12-31\", \"owner_id\": 3, \"skip_asn_if_exists\": false, \"remote_ocr\": false}}','{\"document_id\": 3}',0);
INSERT INTO `documents_paperlesstask` VALUES (4,2,'f376712d-d8c8-4e18-a5fa-dff318481fe2','consume_file','api_upload','success','2026-12-26 11:04:01.317444','2026-12-26 11:04:01.775038','2026-12-26 11:04:20.637798',18.86276,0.457594,'{\"filename\": \"copy.pdf\", \"mime_type\": \"application/pdf\", \"overrides\": {\"filename\": \"copy.pdf\", \"title\": \"Kontoauszug M\\u00e4rz\", \"created\": \"2024-04-30\", \"owner_id\": 2, \"skip_asn_if_exists\": false, \"remote_ocr\": false}}','{\"document_id\": 4}',0);
INSERT INTO `documents_paperlesstask` VALUES (5,2,'8c808ba5-dfd9-4c94-a227-e9657c924501','consume_file','api_upload','success','2026-12-26 11:04:21.131124','2026-12-26 11:04:24.446945','2026-12-26 11:04:25.930545',1.4836,3.315821,'{\"filename\": \"for the workflow.txt\", \"mime_type\": \"text/plain\", \"overrides\": {\"filename\": \"for the workflow.txt\", \"title\": \"Letter\", \"owner_id\": 2, \"skip_asn_if_exists\": false, \"remote_ocr\": false}}','{\"document_id\": 5}',0);
INSERT INTO `documents_paperlesstask` VALUES (6,2,'2b5c1df7-5b06-46b7-ae20-ce9c4af440b7','consume_file','api_upload','success','2026-12-26 11:04:26.822642','2026-12-26 11:04:29.661923','2026-12-26 11:04:30.982523',1.3206,2.839281,'{\"filename\": \"trash.txt\", \"mime_type\": \"text/plain\", \"overrides\": {\"filename\": \"trash.txt\", \"title\": \"In the trash\", \"asn\": 77, \"owner_id\": 2, \"skip_asn_if_exists\": false, \"remote_ocr\": false}}','{\"document_id\": 6}',0);
INSERT INTO `documents_paperlesstask` VALUES (7,2,'d6f7ce9a-d125-4eb3-b359-04a292e52240','consume_file','api_upload','success','2026-12-26 11:04:31.325921','2026-12-26 11:04:35.056980','2026-12-26 11:04:39.816281',4.759301,3.731059,'{\"filename\": \"gone.txt\", \"mime_type\": \"text/plain\", \"overrides\": {\"filename\": \"gone.txt\", \"title\": \"Deleted for good\", \"owner_id\": 2, \"skip_asn_if_exists\": false, \"remote_ocr\": false}}','{\"document_id\": 7}',0);
INSERT INTO `documents_paperlesstask` VALUES (8,2,'f2ece770-5d15-4b6f-a43d-08fb57717dcf','consume_file','web_ui','success','2026-12-26 11:04:46.821236','2026-12-26 11:04:46.838726','2026-12-26 11:04:58.925454',12.086728,0.01749,'{\"filename\": \"v1.pdf\", \"mime_type\": \"application/pdf\", \"overrides\": {\"owner_id\": 2, \"skip_asn_if_exists\": false, \"version_label\": \"Version 1\", \"actor_id\": 2, \"remote_ocr\": false}}','{\"document_id\": 8}',0);
INSERT INTO `documents_paperlesstask` VALUES (9,2,'e83b4d88-23d1-47bf-afc5-0371b54a1d7d','consume_file','web_ui','success','2026-12-26 11:04:59.371124','2026-12-26 11:05:00.485593','2026-12-26 11:05:14.306918',13.821325,1.114469,'{\"filename\": \"v2.pdf\", \"mime_type\": \"application/pdf\", \"overrides\": {\"owner_id\": 2, \"skip_asn_if_exists\": false, \"version_label\": \"Version 2\", \"actor_id\": 2, \"remote_ocr\": false}}','{\"document_id\": 9}',0);
INSERT INTO `documents_paperlesstask` VALUES (10,2,'f1c99e2f-9bca-4ef9-b4a1-94b6098a9606','consume_file','web_ui','success','2026-12-26 11:05:15.167492','2026-12-26 11:05:15.674368','2026-12-26 11:05:21.598069',5.923701,0.506876,'{\"filename\": \"v3.pdf\", \"mime_type\": \"application/pdf\", \"overrides\": {\"owner_id\": 2, \"skip_asn_if_exists\": false, \"version_label\": \"Version 3\", \"actor_id\": 2, \"remote_ocr\": false}}','{\"document_id\": 10}',0);
INSERT INTO `documents_paperlesstask` VALUES (11,NULL,'eb2690b9-6d61-4c82-8090-183049a3950b','build_share_link','manual','success','2026-12-26 11:05:25.443834','2026-12-26 11:05:26.285556','2026-12-26 11:05:26.384899',0.099343,0.841722,'{}',NULL,0);
INSERT INTO `documents_paperlesstask` VALUES (12,NULL,'2cc44651-b113-437e-a787-e5e4a34e80f2','mail_fetch','manual','success','2026-12-26 11:05:33.258128','2026-12-26 11:05:33.291516','2026-12-26 11:05:33.912874',0.621358,0.033388,'{\"account_ids\": [1]}',NULL,0);
INSERT INTO `documents_paperlesstask` VALUES (13,2,'0aa2eece-6b89-4055-8aaf-486eaba8fd80','consume_file','email_consume','success','2026-12-26 11:05:33.854271','2026-12-26 11:05:36.840267','2026-12-26 11:05:38.363869',1.523602,2.985996,'{\"filename\": \"mail.txt\", \"mime_type\": \"text/plain\", \"mailrule_id\": 1, \"overrides\": {\"filename\": \"mail.txt\", \"title\": \"Invoice 1\", \"correspondent_id\": 2, \"document_type_id\": 2, \"tag_ids\": [2], \"owner_id\": 2, \"skip_asn_if_exists\": false, \"remote_ocr\": false}}','{\"document_id\": 11}',0);
CREATE TABLE `documents_savedview` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(128) NOT NULL,
  `sort_field` varchar(128) DEFAULT NULL,
  `sort_reverse` tinyint(1) NOT NULL,
  `page_size` int(10) unsigned DEFAULT NULL CHECK (`page_size` >= 0),
  `display_mode` varchar(128) DEFAULT NULL,
  `display_fields` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`display_fields`)),
  `owner_id` int(11) DEFAULT NULL,
  `icon` varchar(64) NOT NULL,
  PRIMARY KEY (`id`),
  KEY `documents_savedview_owner_id_2df222ee_fk_auth_user_id` (`owner_id`),
  CONSTRAINT `documents_savedview_owner_id_2df222ee_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_savedview` VALUES (1,'All rules','created',1,50,'smallCards','[\"title\", \"tag\", \"custom_field_6\"]',2,'bank');
INSERT INTO `documents_savedview` VALUES (2,'Plain',NULL,0,NULL,NULL,NULL,3,'funnel');
CREATE TABLE `documents_savedviewfilterrule` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `rule_type` smallint(5) unsigned NOT NULL,
  `value` varchar(255) DEFAULT NULL,
  `saved_view_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  KEY `documents_savedviewf_saved_view_id_038e2c89_fk_documents` (`saved_view_id`),
  CONSTRAINT `documents_savedviewf_saved_view_id_038e2c89_fk_documents` FOREIGN KEY (`saved_view_id`) REFERENCES `documents_savedview` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=55 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_savedviewfilterrule` VALUES (1,0,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (2,1,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (3,2,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (4,3,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (5,4,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (6,5,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (7,6,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (8,7,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (9,8,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (10,9,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (11,10,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (12,11,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (13,12,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (14,13,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (15,14,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (16,15,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (17,16,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (18,17,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (19,18,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (20,19,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (21,20,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (22,21,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (23,22,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (24,23,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (25,24,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (26,25,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (27,26,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (28,27,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (29,28,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (30,29,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (31,30,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (32,31,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (33,32,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (34,33,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (35,34,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (36,35,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (37,36,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (38,37,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (39,38,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (40,39,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (41,40,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (42,41,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (43,42,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (44,43,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (45,44,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (46,45,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (47,46,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (48,47,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (49,48,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (50,49,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (51,50,'true',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (52,3,NULL,1);
INSERT INTO `documents_savedviewfilterrule` VALUES (53,6,'2',1);
INSERT INTO `documents_savedviewfilterrule` VALUES (54,6,'1',1);
CREATE TABLE `documents_sharelink` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `deleted_at` datetime(6) DEFAULT NULL,
  `restored_at` datetime(6) DEFAULT NULL,
  `transaction_id` uuid DEFAULT NULL,
  `created` datetime(6) NOT NULL,
  `expiration` datetime(6) DEFAULT NULL,
  `slug` varchar(50) NOT NULL,
  `file_version` varchar(50) NOT NULL,
  `document_id` int(11) NOT NULL,
  `owner_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `slug` (`slug`),
  KEY `documents_sharelink_document_id_1be5ab03_fk_documents` (`document_id`),
  KEY `documents_sharelink_owner_id_3fd35a08_fk_auth_user_id` (`owner_id`),
  KEY `documents_sharelink_created_23f24996` (`created`),
  KEY `documents_sharelink_expiration_152b32a7` (`expiration`),
  CONSTRAINT `documents_sharelink_document_id_1be5ab03_fk_documents` FOREIGN KEY (`document_id`) REFERENCES `documents_document` (`id`),
  CONSTRAINT `documents_sharelink_owner_id_3fd35a08_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=4 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_sharelink` VALUES (1,NULL,NULL,NULL,'2026-12-26 11:05:24.456752',NULL,'rv5WGiO3jtFJuRcXmlZyKKHYVyu2DLUjAk0HcNUOewQzb1X2Q3','original',1,2);
INSERT INTO `documents_sharelink` VALUES (2,NULL,NULL,NULL,'2026-12-26 11:05:24.749998','2029-12-31 22:00:00.000000','HNlM4BR9hebJhX2RrPrMiOOxQOja2W8AZAT2DXcDWRD3D50bJn','archive',2,3);
INSERT INTO `documents_sharelink` VALUES (3,'2026-12-26 11:05:27.986201',NULL,'c44e8918-2da9-467b-a2af-021643e7b497','2026-12-26 11:05:25.082631','2020-01-01 00:00:00.000000','AW7CQzvC2DrRYmJkDTOGMhRn1anviWyoY7AIpDg0eA5ejQ0R5I','archive',6,2);
CREATE TABLE `documents_sharelinkbundle` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `created` datetime(6) NOT NULL,
  `expiration` datetime(6) DEFAULT NULL,
  `slug` varchar(50) NOT NULL,
  `file_version` varchar(50) NOT NULL,
  `status` varchar(50) NOT NULL,
  `size_bytes` int(10) unsigned DEFAULT NULL CHECK (`size_bytes` >= 0),
  `last_error` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`last_error`)),
  `file_path` varchar(512) NOT NULL,
  `built_at` datetime(6) DEFAULT NULL,
  `owner_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `slug` (`slug`),
  KEY `documents_sharelinkbundle_owner_id_9138d0af_fk_auth_user_id` (`owner_id`),
  KEY `documents_sharelinkbundle_created_34f0eb12` (`created`),
  KEY `documents_sharelinkbundle_expiration_158994e9` (`expiration`),
  CONSTRAINT `documents_sharelinkbundle_owner_id_9138d0af_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_sharelinkbundle` VALUES (1,'2026-12-26 11:05:25.412046','2036-12-23 11:05:25.411553','LQnVqGUgiTmelmB6mMg9G7rYlkcSJ5ubsfEvAPAZqJzvWulU4Y','archive','ready',35138,NULL,'LQnVqGUgiTmelmB6mMg9G7rYlkcSJ5ubsfEvAPAZqJzvWulU4Y.zip','2026-12-26 11:05:26.375925',2);
CREATE TABLE `documents_sharelinkbundle_documents` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `sharelinkbundle_id` int(11) NOT NULL,
  `document_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_sharelinkbundl_sharelinkbundle_id_docum_0213b1dd_uniq` (`sharelinkbundle_id`,`document_id`),
  KEY `documents_sharelinkb_document_id_c3012fd7_fk_documents` (`document_id`),
  CONSTRAINT `documents_sharelinkb_document_id_c3012fd7_fk_documents` FOREIGN KEY (`document_id`) REFERENCES `documents_document` (`id`),
  CONSTRAINT `documents_sharelinkb_sharelinkbundle_id_7eca8f52_fk_documents` FOREIGN KEY (`sharelinkbundle_id`) REFERENCES `documents_sharelinkbundle` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_sharelinkbundle_documents` VALUES (1,1,1);
INSERT INTO `documents_sharelinkbundle_documents` VALUES (2,1,2);
CREATE TABLE `documents_storagepath` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(128) NOT NULL,
  `match` varchar(256) NOT NULL,
  `matching_algorithm` smallint(5) unsigned NOT NULL,
  `is_insensitive` tinyint(1) NOT NULL,
  `path` longtext NOT NULL,
  `owner_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_storagepath_unique_name_owner` (`name`,`owner_id`),
  KEY `documents_storagepath_owner_id_c8f01fe8_fk_auth_user_id` (`owner_id`),
  CONSTRAINT `documents_storagepath_owner_id_c8f01fe8_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_storagepath` VALUES (1,'Archive','',1,1,'archive/{{ correspondent }}/{{ title }}',NULL);
INSERT INTO `documents_storagepath` VALUES (2,'Other','',1,1,'{{ title }}',4);
CREATE TABLE `documents_tag` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(128) NOT NULL,
  `match` varchar(256) NOT NULL,
  `matching_algorithm` smallint(5) unsigned NOT NULL,
  `is_insensitive` tinyint(1) NOT NULL,
  `color` varchar(7) NOT NULL,
  `is_inbox_tag` tinyint(1) NOT NULL,
  `owner_id` int(11) DEFAULT NULL,
  `tn_parent_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_tag_unique_name_owner` (`name`,`owner_id`),
  KEY `documents_tag_owner_id_f0875d77_fk_auth_user_id` (`owner_id`),
  KEY `documents_tag_tn_parent_id_59df9f7f_fk_documents_tag_id` (`tn_parent_id`),
  CONSTRAINT `documents_tag_owner_id_f0875d77_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`),
  CONSTRAINT `documents_tag_tn_parent_id_59df9f7f_fk_documents_tag_id` FOREIGN KEY (`tn_parent_id`) REFERENCES `documents_tag` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=7 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_bin;
INSERT INTO `documents_tag` VALUES (1,'Inbox','',0,1,'#1f78b4',1,2,NULL);
INSERT INTO `documents_tag` VALUES (2,'Bank','bank statement',2,1,'#a6cee3',0,NULL,NULL);
INSERT INTO `documents_tag` VALUES (3,'bank','',6,1,'#a6cee3',0,NULL,NULL);
INSERT INTO `documents_tag` VALUES (4,'Konto 😀','',1,1,'#FF00aa',0,2,2);
INSERT INTO `documents_tag` VALUES (5,'Geschlossen','',1,1,'#a6cee3',0,2,4);
INSERT INTO `documents_tag` VALUES (6,'Bank','^a+$',4,0,'#a6cee3',0,3,NULL);
CREATE TABLE `documents_uisettings` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `settings` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`settings`)),
  `user_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `user_id` (`user_id`),
  CONSTRAINT `documents_uisettings_user_id_2df2adc2_fk_auth_user_id` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_uisettings` VALUES (1,'{\"language\": \"de-de\", \"dark_mode\": {\"enabled\": \"true\"}, \"unknown\": {\"key\": [1, null]}, \"saved_views\": {\"dashboard_views_visible_ids\": [1], \"sidebar_views_visible_ids\": [1, 2]}, \"permissions\": {\"default_owner\": 3, \"default_view_users\": [4]}}',2);
INSERT INTO `documents_uisettings` VALUES (2,'{\"documentListSize\": 25}',3);
CREATE TABLE `documents_workflow` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(256) NOT NULL,
  `order` int(11) NOT NULL,
  `enabled` tinyint(1) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `name` (`name`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflow` VALUES (1,'New documents',1,1);
INSERT INTO `documents_workflow` VALUES (2,'Everything',-1,0);
CREATE TABLE `documents_workflow_actions` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflow_id` int(11) NOT NULL,
  `workflowaction_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflow_actio_workflow_id_workflowacti_314baf08_uniq` (`workflow_id`,`workflowaction_id`),
  KEY `documents_workflow_a_workflowaction_id_7ed6a4fa_fk_documents` (`workflowaction_id`),
  CONSTRAINT `documents_workflow_a_workflow_id_5445f1de_fk_documents` FOREIGN KEY (`workflow_id`) REFERENCES `documents_workflow` (`id`),
  CONSTRAINT `documents_workflow_a_workflowaction_id_7ed6a4fa_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=10 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflow_actions` VALUES (1,1,1);
INSERT INTO `documents_workflow_actions` VALUES (2,1,2);
INSERT INTO `documents_workflow_actions` VALUES (3,2,3);
INSERT INTO `documents_workflow_actions` VALUES (4,2,4);
INSERT INTO `documents_workflow_actions` VALUES (5,2,5);
INSERT INTO `documents_workflow_actions` VALUES (6,2,6);
INSERT INTO `documents_workflow_actions` VALUES (7,2,7);
INSERT INTO `documents_workflow_actions` VALUES (8,2,8);
INSERT INTO `documents_workflow_actions` VALUES (9,2,9);
CREATE TABLE `documents_workflow_triggers` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflow_id` int(11) NOT NULL,
  `workflowtrigger_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflow_trigg_workflow_id_workflowtrig_379ec41b_uniq` (`workflow_id`,`workflowtrigger_id`),
  KEY `documents_workflow_t_workflowtrigger_id_566f2a31_fk_documents` (`workflowtrigger_id`),
  CONSTRAINT `documents_workflow_t_workflow_id_77d63852_fk_documents` FOREIGN KEY (`workflow_id`) REFERENCES `documents_workflow` (`id`),
  CONSTRAINT `documents_workflow_t_workflowtrigger_id_566f2a31_fk_documents` FOREIGN KEY (`workflowtrigger_id`) REFERENCES `documents_workflowtrigger` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=6 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflow_triggers` VALUES (1,1,1);
INSERT INTO `documents_workflow_triggers` VALUES (2,2,2);
INSERT INTO `documents_workflow_triggers` VALUES (3,2,3);
INSERT INTO `documents_workflow_triggers` VALUES (4,2,4);
INSERT INTO `documents_workflow_triggers` VALUES (5,2,5);
CREATE TABLE `documents_workflowaction` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `type` smallint(5) unsigned NOT NULL,
  `order` int(10) unsigned NOT NULL CHECK (`order` >= 0),
  `assign_title` longtext DEFAULT NULL,
  `assign_custom_fields_values` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`assign_custom_fields_values`)),
  `remove_all_tags` tinyint(1) NOT NULL,
  `remove_all_document_types` tinyint(1) NOT NULL,
  `remove_all_correspondents` tinyint(1) NOT NULL,
  `remove_all_storage_paths` tinyint(1) NOT NULL,
  `remove_all_owners` tinyint(1) NOT NULL,
  `remove_all_permissions` tinyint(1) NOT NULL,
  `remove_all_custom_fields` tinyint(1) NOT NULL,
  `assign_correspondent_id` int(11) DEFAULT NULL,
  `assign_document_type_id` int(11) DEFAULT NULL,
  `assign_owner_id` int(11) DEFAULT NULL,
  `assign_storage_path_id` int(11) DEFAULT NULL,
  `email_id` int(11) DEFAULT NULL,
  `webhook_id` int(11) DEFAULT NULL,
  `passwords` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`passwords`)),
  `ai_create_missing` tinyint(1) NOT NULL,
  `ai_overwrite_existing` tinyint(1) NOT NULL,
  `ai_suggestion_fields` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`ai_suggestion_fields`)),
  PRIMARY KEY (`id`),
  KEY `documents_workflowac_assign_correspondent_2292447e_fk_documents` (`assign_correspondent_id`),
  KEY `documents_workflowac_assign_document_type_4d37bd10_fk_documents` (`assign_document_type_id`),
  KEY `documents_workflowac_assign_owner_id_a409d275_fk_auth_user` (`assign_owner_id`),
  KEY `documents_workflowac_assign_storage_path__6fec4231_fk_documents` (`assign_storage_path_id`),
  KEY `documents_workflowac_email_id_3b59174d_fk_documents` (`email_id`),
  KEY `documents_workflowac_webhook_id_1011297c_fk_documents` (`webhook_id`),
  CONSTRAINT `documents_workflowac_assign_correspondent_2292447e_fk_documents` FOREIGN KEY (`assign_correspondent_id`) REFERENCES `documents_correspondent` (`id`),
  CONSTRAINT `documents_workflowac_assign_document_type_4d37bd10_fk_documents` FOREIGN KEY (`assign_document_type_id`) REFERENCES `documents_documenttype` (`id`),
  CONSTRAINT `documents_workflowac_assign_owner_id_a409d275_fk_auth_user` FOREIGN KEY (`assign_owner_id`) REFERENCES `auth_user` (`id`),
  CONSTRAINT `documents_workflowac_assign_storage_path__6fec4231_fk_documents` FOREIGN KEY (`assign_storage_path_id`) REFERENCES `documents_storagepath` (`id`),
  CONSTRAINT `documents_workflowac_email_id_3b59174d_fk_documents` FOREIGN KEY (`email_id`) REFERENCES `documents_workflowactionemail` (`id`),
  CONSTRAINT `documents_workflowac_webhook_id_1011297c_fk_documents` FOREIGN KEY (`webhook_id`) REFERENCES `documents_workflowactionwebhook` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=10 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction` VALUES (1,1,0,'{{ doc_title }} by workflow','{\"1\": \"by workflow\", \"6\": 7}',0,0,0,0,0,0,0,1,1,3,1,NULL,NULL,NULL,0,0,NULL);
INSERT INTO `documents_workflowaction` VALUES (2,2,1,NULL,'{}',0,0,0,0,0,0,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,0,NULL);
INSERT INTO `documents_workflowaction` VALUES (3,3,0,NULL,'{}',0,0,0,0,0,0,0,NULL,NULL,NULL,NULL,1,NULL,NULL,0,0,NULL);
INSERT INTO `documents_workflowaction` VALUES (4,4,1,NULL,'{}',0,0,0,0,0,0,0,NULL,NULL,NULL,NULL,NULL,1,NULL,0,0,NULL);
INSERT INTO `documents_workflowaction` VALUES (5,5,2,NULL,'{}',0,0,0,0,0,0,0,NULL,NULL,NULL,NULL,NULL,NULL,'[\"removed\"]',0,0,NULL);
INSERT INTO `documents_workflowaction` VALUES (6,6,3,NULL,'{}',0,0,0,0,0,0,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,0,NULL);
INSERT INTO `documents_workflowaction` VALUES (7,7,4,NULL,'{}',0,0,0,0,0,0,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,0,NULL);
INSERT INTO `documents_workflowaction` VALUES (8,8,5,NULL,'{}',0,0,0,0,0,0,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,1,0,'[\"title\", \"tags\"]');
INSERT INTO `documents_workflowaction` VALUES (9,2,6,NULL,'{}',1,1,1,1,1,1,1,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,0,NULL);
CREATE TABLE `documents_workflowaction_assign_change_groups` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `group_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_group__45663b3e_uniq` (`workflowaction_id`,`group_id`),
  KEY `documents_workflowac_group_id_a6d3bc2c_fk_auth_grou` (`group_id`),
  CONSTRAINT `documents_workflowac_group_id_a6d3bc2c_fk_auth_grou` FOREIGN KEY (`group_id`) REFERENCES `auth_group` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_03784a7e_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_assign_change_groups` VALUES (1,1,2);
CREATE TABLE `documents_workflowaction_assign_change_users` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `user_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_user_i_3c0995e7_uniq` (`workflowaction_id`,`user_id`),
  KEY `documents_workflowac_user_id_73bec49c_fk_auth_user` (`user_id`),
  CONSTRAINT `documents_workflowac_user_id_73bec49c_fk_auth_user` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_bcc0465a_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_assign_change_users` VALUES (1,1,4);
CREATE TABLE `documents_workflowaction_assign_custom_fields` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `customfield_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_custom_7325b36e_uniq` (`workflowaction_id`,`customfield_id`),
  KEY `documents_workflowac_customfield_id_09df9cc4_fk_documents` (`customfield_id`),
  CONSTRAINT `documents_workflowac_customfield_id_09df9cc4_fk_documents` FOREIGN KEY (`customfield_id`) REFERENCES `documents_customfield` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_518e70e5_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_assign_custom_fields` VALUES (1,1,1);
INSERT INTO `documents_workflowaction_assign_custom_fields` VALUES (2,1,6);
CREATE TABLE `documents_workflowaction_assign_tags` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `tag_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_tag_id_0d903a8d_uniq` (`workflowaction_id`,`tag_id`),
  KEY `documents_workflowac_tag_id_6770cb84_fk_documents` (`tag_id`),
  CONSTRAINT `documents_workflowac_tag_id_6770cb84_fk_documents` FOREIGN KEY (`tag_id`) REFERENCES `documents_tag` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_cc9ef2da_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_assign_tags` VALUES (1,1,2);
CREATE TABLE `documents_workflowaction_assign_view_groups` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `group_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_group__7418d9f8_uniq` (`workflowaction_id`,`group_id`),
  KEY `documents_workflowac_group_id_0ff4e812_fk_auth_grou` (`group_id`),
  CONSTRAINT `documents_workflowac_group_id_0ff4e812_fk_auth_grou` FOREIGN KEY (`group_id`) REFERENCES `auth_group` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_f8ef83c1_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_assign_view_groups` VALUES (1,1,1);
CREATE TABLE `documents_workflowaction_assign_view_users` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `user_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_user_i_8765917e_uniq` (`workflowaction_id`,`user_id`),
  KEY `documents_workflowac_user_id_24b6d448_fk_auth_user` (`user_id`),
  CONSTRAINT `documents_workflowac_user_id_24b6d448_fk_auth_user` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_79b5b0b4_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_assign_view_users` VALUES (1,1,4);
CREATE TABLE `documents_workflowaction_remove_change_groups` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `group_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_group__4103392d_uniq` (`workflowaction_id`,`group_id`),
  KEY `documents_workflowac_group_id_905a1a61_fk_auth_grou` (`group_id`),
  CONSTRAINT `documents_workflowac_group_id_905a1a61_fk_auth_grou` FOREIGN KEY (`group_id`) REFERENCES `auth_group` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_6629046f_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_remove_change_groups` VALUES (1,2,1);
CREATE TABLE `documents_workflowaction_remove_change_users` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `user_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_user_i_941e6bd9_uniq` (`workflowaction_id`,`user_id`),
  KEY `documents_workflowac_user_id_ff94707a_fk_auth_user` (`user_id`),
  CONSTRAINT `documents_workflowac_user_id_ff94707a_fk_auth_user` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_beae1e27_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_remove_change_users` VALUES (1,2,3);
CREATE TABLE `documents_workflowaction_remove_correspondents` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `correspondent_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_corres_1f286308_uniq` (`workflowaction_id`,`correspondent_id`),
  KEY `documents_workflowac_correspondent_id_16093a7c_fk_documents` (`correspondent_id`),
  CONSTRAINT `documents_workflowac_correspondent_id_16093a7c_fk_documents` FOREIGN KEY (`correspondent_id`) REFERENCES `documents_correspondent` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_4ec66e2f_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_remove_correspondents` VALUES (1,2,2);
CREATE TABLE `documents_workflowaction_remove_custom_fields` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `customfield_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_custom_ae47c643_uniq` (`workflowaction_id`,`customfield_id`),
  KEY `documents_workflowac_customfield_id_80028fe8_fk_documents` (`customfield_id`),
  CONSTRAINT `documents_workflowac_customfield_id_80028fe8_fk_documents` FOREIGN KEY (`customfield_id`) REFERENCES `documents_customfield` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_edf3a9f1_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_remove_custom_fields` VALUES (1,2,3);
CREATE TABLE `documents_workflowaction_remove_document_types` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `documenttype_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_docume_50d4bf5f_uniq` (`workflowaction_id`,`documenttype_id`),
  KEY `documents_workflowac_documenttype_id_f99ac948_fk_documents` (`documenttype_id`),
  CONSTRAINT `documents_workflowac_documenttype_id_f99ac948_fk_documents` FOREIGN KEY (`documenttype_id`) REFERENCES `documents_documenttype` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_d80bd370_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_remove_document_types` VALUES (1,2,2);
CREATE TABLE `documents_workflowaction_remove_owners` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `user_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_user_i_2a14ca1c_uniq` (`workflowaction_id`,`user_id`),
  KEY `documents_workflowac_user_id_b9cd308d_fk_auth_user` (`user_id`),
  CONSTRAINT `documents_workflowac_user_id_b9cd308d_fk_auth_user` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_27560d24_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_remove_owners` VALUES (1,2,4);
CREATE TABLE `documents_workflowaction_remove_storage_paths` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `storagepath_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_storag_6db77de5_uniq` (`workflowaction_id`,`storagepath_id`),
  KEY `documents_workflowac_storagepath_id_3f0130af_fk_documents` (`storagepath_id`),
  CONSTRAINT `documents_workflowac_storagepath_id_3f0130af_fk_documents` FOREIGN KEY (`storagepath_id`) REFERENCES `documents_storagepath` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_1b269578_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_remove_storage_paths` VALUES (1,2,2);
CREATE TABLE `documents_workflowaction_remove_tags` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `tag_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_tag_id_e1afdcb9_uniq` (`workflowaction_id`,`tag_id`),
  KEY `documents_workflowac_tag_id_981465ff_fk_documents` (`tag_id`),
  CONSTRAINT `documents_workflowac_tag_id_981465ff_fk_documents` FOREIGN KEY (`tag_id`) REFERENCES `documents_tag` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_921c52c0_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_remove_tags` VALUES (1,2,1);
CREATE TABLE `documents_workflowaction_remove_view_groups` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `group_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_group__84d7de00_uniq` (`workflowaction_id`,`group_id`),
  KEY `documents_workflowac_group_id_43f07529_fk_auth_grou` (`group_id`),
  CONSTRAINT `documents_workflowac_group_id_43f07529_fk_auth_grou` FOREIGN KEY (`group_id`) REFERENCES `auth_group` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_8c532b6c_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_remove_view_groups` VALUES (1,2,2);
CREATE TABLE `documents_workflowaction_remove_view_users` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowaction_id` int(11) NOT NULL,
  `user_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowaction_workflowaction_id_user_i_73b4501a_uniq` (`workflowaction_id`,`user_id`),
  KEY `documents_workflowac_user_id_1939732e_fk_auth_user` (`user_id`),
  CONSTRAINT `documents_workflowac_user_id_1939732e_fk_auth_user` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`),
  CONSTRAINT `documents_workflowac_workflowaction_id_4aa554c0_fk_documents` FOREIGN KEY (`workflowaction_id`) REFERENCES `documents_workflowaction` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowaction_remove_view_users` VALUES (1,2,3);
CREATE TABLE `documents_workflowactionemail` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `subject` varchar(256) NOT NULL,
  `body` longtext NOT NULL,
  `to` longtext NOT NULL,
  `include_document` tinyint(1) NOT NULL,
  PRIMARY KEY (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowactionemail` VALUES (1,'New: {{ doc_title }}','Hello','a@example.test,b@example.test',1);
CREATE TABLE `documents_workflowactionwebhook` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `url` varchar(256) NOT NULL,
  `use_params` tinyint(1) NOT NULL,
  `as_json` tinyint(1) NOT NULL,
  `params` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`params`)),
  `body` longtext DEFAULT NULL,
  `headers` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`headers`)),
  `include_document` tinyint(1) NOT NULL,
  PRIMARY KEY (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowactionwebhook` VALUES (1,'http://hook.example.test/',1,1,'{\"title\": \"{{ doc_title }}\"}',NULL,'{\"Authorization\": \"removed\"}',0);
CREATE TABLE `documents_workflowrun` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `deleted_at` datetime(6) DEFAULT NULL,
  `restored_at` datetime(6) DEFAULT NULL,
  `transaction_id` uuid DEFAULT NULL,
  `type` smallint(5) unsigned DEFAULT NULL,
  `run_at` datetime(6) NOT NULL,
  `document_id` int(11) DEFAULT NULL,
  `workflow_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  KEY `documents_workflowru_document_id_dc6f429b_fk_documents` (`document_id`),
  KEY `documents_workflowru_workflow_id_bec88108_fk_documents` (`workflow_id`),
  KEY `documents_workflowrun_run_at_7b149df1` (`run_at`),
  CONSTRAINT `documents_workflowru_document_id_dc6f429b_fk_documents` FOREIGN KEY (`document_id`) REFERENCES `documents_document` (`id`),
  CONSTRAINT `documents_workflowru_workflow_id_bec88108_fk_documents` FOREIGN KEY (`workflow_id`) REFERENCES `documents_workflow` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowrun` VALUES (1,NULL,NULL,NULL,2,'2026-12-26 11:04:25.516525',5,1);
CREATE TABLE `documents_workflowtrigger` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `type` smallint(5) unsigned NOT NULL,
  `sources` varchar(7) NOT NULL,
  `filter_path` varchar(256) DEFAULT NULL,
  `filter_filename` varchar(256) DEFAULT NULL,
  `match` varchar(256) NOT NULL,
  `matching_algorithm` smallint(5) unsigned NOT NULL,
  `is_insensitive` tinyint(1) NOT NULL,
  `filter_custom_field_query` longtext DEFAULT NULL,
  `schedule_offset_days` int(11) NOT NULL,
  `schedule_is_recurring` tinyint(1) NOT NULL,
  `schedule_recurring_interval_days` int(10) unsigned NOT NULL CHECK (`schedule_recurring_interval_days` >= 0),
  `schedule_date_field` varchar(20) NOT NULL,
  `filter_has_correspondent_id` int(11) DEFAULT NULL,
  `filter_has_document_type_id` int(11) DEFAULT NULL,
  `filter_has_storage_path_id` int(11) DEFAULT NULL,
  `filter_mailrule_id` int(11) DEFAULT NULL,
  `schedule_date_custom_field_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `documents_workflowtr_filter_has_correspon_cd1d603d_fk_documents` (`filter_has_correspondent_id`),
  KEY `documents_workflowtr_filter_has_document__a7f7f504_fk_documents` (`filter_has_document_type_id`),
  KEY `documents_workflowtr_filter_has_storage_p_c4d7cab1_fk_documents` (`filter_has_storage_path_id`),
  KEY `documents_workflowtr_filter_mailrule_id_6e1798b1_fk_paperless` (`filter_mailrule_id`),
  KEY `documents_workflowtr_schedule_date_custom_450a569a_fk_documents` (`schedule_date_custom_field_id`),
  CONSTRAINT `documents_workflowtr_filter_has_correspon_cd1d603d_fk_documents` FOREIGN KEY (`filter_has_correspondent_id`) REFERENCES `documents_correspondent` (`id`),
  CONSTRAINT `documents_workflowtr_filter_has_document__a7f7f504_fk_documents` FOREIGN KEY (`filter_has_document_type_id`) REFERENCES `documents_documenttype` (`id`),
  CONSTRAINT `documents_workflowtr_filter_has_storage_p_c4d7cab1_fk_documents` FOREIGN KEY (`filter_has_storage_path_id`) REFERENCES `documents_storagepath` (`id`),
  CONSTRAINT `documents_workflowtr_filter_mailrule_id_6e1798b1_fk_paperless` FOREIGN KEY (`filter_mailrule_id`) REFERENCES `paperless_mail_mailrule` (`id`),
  CONSTRAINT `documents_workflowtr_schedule_date_custom_450a569a_fk_documents` FOREIGN KEY (`schedule_date_custom_field_id`) REFERENCES `documents_customfield` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=6 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowtrigger` VALUES (1,2,'1,2,3',NULL,'*workflow*','',0,1,NULL,0,0,1,'added',NULL,NULL,NULL,NULL,NULL);
INSERT INTO `documents_workflowtrigger` VALUES (2,1,'1,3','*/in/*','*.pdf','',0,1,NULL,0,0,1,'added',NULL,NULL,NULL,NULL,NULL);
INSERT INTO `documents_workflowtrigger` VALUES (3,3,'1,2,3',NULL,NULL,'a.c',4,0,'[6, \"gt\", 5]',0,0,1,'added',1,1,1,NULL,NULL);
INSERT INTO `documents_workflowtrigger` VALUES (4,4,'1,2,3',NULL,NULL,'',0,1,NULL,-7,1,30,'custom_field',NULL,NULL,NULL,NULL,4);
INSERT INTO `documents_workflowtrigger` VALUES (5,5,'1,2,3',NULL,NULL,'',0,1,NULL,0,0,1,'added',NULL,NULL,NULL,NULL,NULL);
CREATE TABLE `documents_workflowtrigger_filter_has_all_tags` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowtrigger_id` int(11) NOT NULL,
  `tag_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowtrigge_workflowtrigger_id_tag_i_6e2b6462_uniq` (`workflowtrigger_id`,`tag_id`),
  KEY `documents_workflowtr_tag_id_de7224c0_fk_documents` (`tag_id`),
  CONSTRAINT `documents_workflowtr_tag_id_de7224c0_fk_documents` FOREIGN KEY (`tag_id`) REFERENCES `documents_tag` (`id`),
  CONSTRAINT `documents_workflowtr_workflowtrigger_id_da8dc5d4_fk_documents` FOREIGN KEY (`workflowtrigger_id`) REFERENCES `documents_workflowtrigger` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowtrigger_filter_has_all_tags` VALUES (1,3,2);
CREATE TABLE `documents_workflowtrigger_filter_has_any_correspondents` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowtrigger_id` int(11) NOT NULL,
  `correspondent_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowtrigge_workflowtrigger_id_corre_e29ccd76_uniq` (`workflowtrigger_id`,`correspondent_id`),
  KEY `documents_workflowtr_correspondent_id_e2f177b2_fk_documents` (`correspondent_id`),
  CONSTRAINT `documents_workflowtr_correspondent_id_e2f177b2_fk_documents` FOREIGN KEY (`correspondent_id`) REFERENCES `documents_correspondent` (`id`),
  CONSTRAINT `documents_workflowtr_workflowtrigger_id_4a205aa9_fk_documents` FOREIGN KEY (`workflowtrigger_id`) REFERENCES `documents_workflowtrigger` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowtrigger_filter_has_any_correspondents` VALUES (1,3,1);
INSERT INTO `documents_workflowtrigger_filter_has_any_correspondents` VALUES (2,3,2);
CREATE TABLE `documents_workflowtrigger_filter_has_any_document_types` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowtrigger_id` int(11) NOT NULL,
  `documenttype_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowtrigge_workflowtrigger_id_docum_34054bbd_uniq` (`workflowtrigger_id`,`documenttype_id`),
  KEY `documents_workflowtr_documenttype_id_e1418db1_fk_documents` (`documenttype_id`),
  CONSTRAINT `documents_workflowtr_documenttype_id_e1418db1_fk_documents` FOREIGN KEY (`documenttype_id`) REFERENCES `documents_documenttype` (`id`),
  CONSTRAINT `documents_workflowtr_workflowtrigger_id_8665ee72_fk_documents` FOREIGN KEY (`workflowtrigger_id`) REFERENCES `documents_workflowtrigger` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowtrigger_filter_has_any_document_types` VALUES (1,3,1);
CREATE TABLE `documents_workflowtrigger_filter_has_any_storage_paths` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowtrigger_id` int(11) NOT NULL,
  `storagepath_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowtrigge_workflowtrigger_id_stora_da181eda_uniq` (`workflowtrigger_id`,`storagepath_id`),
  KEY `documents_workflowtr_storagepath_id_4f759b0d_fk_documents` (`storagepath_id`),
  CONSTRAINT `documents_workflowtr_storagepath_id_4f759b0d_fk_documents` FOREIGN KEY (`storagepath_id`) REFERENCES `documents_storagepath` (`id`),
  CONSTRAINT `documents_workflowtr_workflowtrigger_id_5e9a227f_fk_documents` FOREIGN KEY (`workflowtrigger_id`) REFERENCES `documents_workflowtrigger` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowtrigger_filter_has_any_storage_paths` VALUES (1,3,1);
CREATE TABLE `documents_workflowtrigger_filter_has_not_correspondents` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowtrigger_id` int(11) NOT NULL,
  `correspondent_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowtrigge_workflowtrigger_id_corre_8ef9cd55_uniq` (`workflowtrigger_id`,`correspondent_id`),
  KEY `documents_workflowtr_correspondent_id_ac4a7d73_fk_documents` (`correspondent_id`),
  CONSTRAINT `documents_workflowtr_correspondent_id_ac4a7d73_fk_documents` FOREIGN KEY (`correspondent_id`) REFERENCES `documents_correspondent` (`id`),
  CONSTRAINT `documents_workflowtr_workflowtrigger_id_bdf4f6cc_fk_documents` FOREIGN KEY (`workflowtrigger_id`) REFERENCES `documents_workflowtrigger` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowtrigger_filter_has_not_correspondents` VALUES (1,3,2);
CREATE TABLE `documents_workflowtrigger_filter_has_not_document_types` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowtrigger_id` int(11) NOT NULL,
  `documenttype_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowtrigge_workflowtrigger_id_docum_bdfd1b51_uniq` (`workflowtrigger_id`,`documenttype_id`),
  KEY `documents_workflowtr_documenttype_id_395d37fa_fk_documents` (`documenttype_id`),
  CONSTRAINT `documents_workflowtr_documenttype_id_395d37fa_fk_documents` FOREIGN KEY (`documenttype_id`) REFERENCES `documents_documenttype` (`id`),
  CONSTRAINT `documents_workflowtr_workflowtrigger_id_d0ca143d_fk_documents` FOREIGN KEY (`workflowtrigger_id`) REFERENCES `documents_workflowtrigger` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowtrigger_filter_has_not_document_types` VALUES (1,3,2);
CREATE TABLE `documents_workflowtrigger_filter_has_not_storage_paths` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowtrigger_id` int(11) NOT NULL,
  `storagepath_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowtrigge_workflowtrigger_id_stora_55a2c0ef_uniq` (`workflowtrigger_id`,`storagepath_id`),
  KEY `documents_workflowtr_storagepath_id_b49241eb_fk_documents` (`storagepath_id`),
  CONSTRAINT `documents_workflowtr_storagepath_id_b49241eb_fk_documents` FOREIGN KEY (`storagepath_id`) REFERENCES `documents_storagepath` (`id`),
  CONSTRAINT `documents_workflowtr_workflowtrigger_id_0e4ae5ac_fk_documents` FOREIGN KEY (`workflowtrigger_id`) REFERENCES `documents_workflowtrigger` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowtrigger_filter_has_not_storage_paths` VALUES (1,3,2);
CREATE TABLE `documents_workflowtrigger_filter_has_not_tags` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowtrigger_id` int(11) NOT NULL,
  `tag_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowtrigge_workflowtrigger_id_tag_i_af9e82bb_uniq` (`workflowtrigger_id`,`tag_id`),
  KEY `documents_workflowtr_tag_id_496459b6_fk_documents` (`tag_id`),
  CONSTRAINT `documents_workflowtr_tag_id_496459b6_fk_documents` FOREIGN KEY (`tag_id`) REFERENCES `documents_tag` (`id`),
  CONSTRAINT `documents_workflowtr_workflowtrigger_id_b1a69716_fk_documents` FOREIGN KEY (`workflowtrigger_id`) REFERENCES `documents_workflowtrigger` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowtrigger_filter_has_not_tags` VALUES (1,3,1);
CREATE TABLE `documents_workflowtrigger_filter_has_tags` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `workflowtrigger_id` int(11) NOT NULL,
  `tag_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `documents_workflowtrigge_workflowtrigger_id_tag_i_dbb02540_uniq` (`workflowtrigger_id`,`tag_id`),
  KEY `documents_workflowtr_tag_id_f5d3bce9_fk_documents` (`tag_id`),
  CONSTRAINT `documents_workflowtr_tag_id_f5d3bce9_fk_documents` FOREIGN KEY (`tag_id`) REFERENCES `documents_tag` (`id`),
  CONSTRAINT `documents_workflowtr_workflowtrigger_id_844712e1_fk_documents` FOREIGN KEY (`workflowtrigger_id`) REFERENCES `documents_workflowtrigger` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `documents_workflowtrigger_filter_has_tags` VALUES (1,3,2);
INSERT INTO `documents_workflowtrigger_filter_has_tags` VALUES (2,3,4);
CREATE TABLE `guardian_groupobjectpermission` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `object_pk` varchar(255) NOT NULL,
  `content_type_id` int(11) NOT NULL,
  `group_id` int(11) NOT NULL,
  `permission_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `guardian_groupobjectperm_group_id_permission_id_o_3f189f7c_uniq` (`group_id`,`permission_id`,`object_pk`),
  KEY `guardian_groupobjectpermission_content_type_id_7ade36b8` (`content_type_id`),
  KEY `guardian_gr_permiss_83545c_idx` (`permission_id`,`group_id`,`content_type_id`,`object_pk`),
  KEY `guardian_gr_group_i_9e7d12_idx` (`group_id`,`content_type_id`,`object_pk`),
  CONSTRAINT `guardian_groupobject_content_type_id_7ade36b8_fk_django_co` FOREIGN KEY (`content_type_id`) REFERENCES `django_content_type` (`id`),
  CONSTRAINT `guardian_groupobject_group_id_4bbbfb62_fk_auth_grou` FOREIGN KEY (`group_id`) REFERENCES `auth_group` (`id`),
  CONSTRAINT `guardian_groupobject_permission_id_36572738_fk_auth_perm` FOREIGN KEY (`permission_id`) REFERENCES `auth_permission` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=8 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `guardian_groupobjectpermission` VALUES (1,'2',13,1,52);
INSERT INTO `guardian_groupobjectpermission` VALUES (6,'2',17,2,66);
INSERT INTO `guardian_groupobjectpermission` VALUES (3,'5',17,2,66);
INSERT INTO `guardian_groupobjectpermission` VALUES (5,'2',17,1,68);
INSERT INTO `guardian_groupobjectpermission` VALUES (2,'5',17,1,68);
INSERT INTO `guardian_groupobjectpermission` VALUES (7,'2',17,2,68);
CREATE TABLE `guardian_userobjectpermission` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `object_pk` varchar(255) NOT NULL,
  `content_type_id` int(11) NOT NULL,
  `permission_id` int(11) NOT NULL,
  `user_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `guardian_userobjectpermi_user_id_permission_id_ob_b0b3d2fc_uniq` (`user_id`,`permission_id`,`object_pk`),
  KEY `guardian_userobjectpermission_content_type_id_2e892405` (`content_type_id`),
  KEY `guardian_us_permiss_e5749c_idx` (`permission_id`,`user_id`,`content_type_id`,`object_pk`),
  KEY `guardian_us_user_id_8eae14_idx` (`user_id`,`content_type_id`,`object_pk`),
  CONSTRAINT `guardian_userobjectp_content_type_id_2e892405_fk_django_co` FOREIGN KEY (`content_type_id`) REFERENCES `django_content_type` (`id`),
  CONSTRAINT `guardian_userobjectp_permission_id_71807bfc_fk_auth_perm` FOREIGN KEY (`permission_id`) REFERENCES `auth_permission` (`id`),
  CONSTRAINT `guardian_userobjectpermission_user_id_d5c1e964_fk_auth_user_id` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=10 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `guardian_userobjectpermission` VALUES (2,'2',13,50,3);
INSERT INTO `guardian_userobjectpermission` VALUES (1,'2',13,52,3);
INSERT INTO `guardian_userobjectpermission` VALUES (4,'2',14,56,4);
INSERT INTO `guardian_userobjectpermission` VALUES (6,'5',17,66,4);
INSERT INTO `guardian_userobjectpermission` VALUES (8,'2',17,68,4);
INSERT INTO `guardian_userobjectpermission` VALUES (5,'5',17,68,4);
INSERT INTO `guardian_userobjectpermission` VALUES (9,'2',22,88,4);
CREATE TABLE `mfa_authenticator` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `type` varchar(20) NOT NULL,
  `data` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL CHECK (json_valid(`data`)),
  `user_id` int(11) NOT NULL,
  `created_at` datetime(6) NOT NULL,
  `last_used_at` datetime(6) DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `mfa_authenticator_user_id_0c3a50c0` (`user_id`),
  CONSTRAINT `mfa_authenticator_user_id_0c3a50c0_fk_auth_user_id` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `mfa_authenticator` VALUES (1,'totp','{\"secret\": \"removed\"}',6,'2026-12-26 11:05:43.671571',NULL);
INSERT INTO `mfa_authenticator` VALUES (2,'recovery_codes','{\"seed\": \"removed\", \"used_mask\": 2}',6,'2026-12-26 11:05:43.678463',NULL);
CREATE TABLE `paperless_applicationconfiguration` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `output_type` varchar(8) DEFAULT NULL,
  `pages` smallint(5) unsigned DEFAULT NULL,
  `language` varchar(32) DEFAULT NULL,
  `mode` varchar(16) DEFAULT NULL,
  `image_dpi` smallint(5) unsigned DEFAULT NULL,
  `unpaper_clean` varchar(16) DEFAULT NULL,
  `deskew` tinyint(1) DEFAULT NULL,
  `rotate_pages` tinyint(1) DEFAULT NULL,
  `rotate_pages_threshold` double DEFAULT NULL,
  `max_image_pixels` double DEFAULT NULL,
  `color_conversion_strategy` varchar(32) DEFAULT NULL,
  `user_args` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`user_args`)),
  `app_logo` varchar(100) DEFAULT NULL,
  `app_title` varchar(48) DEFAULT NULL,
  `barcode_asn_prefix` varchar(32) DEFAULT NULL,
  `barcode_dpi` smallint(5) unsigned DEFAULT NULL,
  `barcode_enable_asn` tinyint(1) DEFAULT NULL,
  `barcode_enable_tag` tinyint(1) DEFAULT NULL,
  `barcode_enable_tiff_support` tinyint(1) DEFAULT NULL,
  `barcode_max_pages` smallint(5) unsigned DEFAULT NULL,
  `barcode_retain_split_pages` tinyint(1) DEFAULT NULL,
  `barcode_string` varchar(32) DEFAULT NULL,
  `barcode_tag_mapping` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`barcode_tag_mapping`)),
  `barcode_upscale` double DEFAULT NULL,
  `barcodes_enabled` tinyint(1) DEFAULT NULL,
  `ai_enabled` tinyint(1) DEFAULT NULL,
  `llm_api_key` varchar(1024) DEFAULT NULL,
  `llm_backend` varchar(128) DEFAULT NULL,
  `llm_embedding_backend` varchar(128) DEFAULT NULL,
  `llm_embedding_model` varchar(128) DEFAULT NULL,
  `llm_endpoint` varchar(256) DEFAULT NULL,
  `llm_model` varchar(128) DEFAULT NULL,
  `barcode_tag_split` tinyint(1) DEFAULT NULL,
  `archive_file_generation` varchar(8) DEFAULT NULL,
  `llm_embedding_endpoint` varchar(256) DEFAULT NULL,
  `llm_embedding_chunk_size` smallint(5) unsigned DEFAULT NULL CHECK (`llm_embedding_chunk_size` >= 0),
  `llm_context_size` int(10) unsigned DEFAULT NULL CHECK (`llm_context_size` >= 0),
  `llm_output_language` varchar(32) DEFAULT NULL,
  `llm_request_timeout` smallint(5) unsigned DEFAULT NULL CHECK (`llm_request_timeout` >= 0),
  `remote_ocr_api_key` varchar(1024) DEFAULT NULL,
  `remote_ocr_endpoint` varchar(256) DEFAULT NULL,
  `remote_ocr_engine` varchar(32) DEFAULT NULL,
  `remote_ocr_mode` varchar(32) DEFAULT NULL,
  `llm_embedding_api_key` varchar(1024) DEFAULT NULL,
  `barcode_store_values` tinyint(1) DEFAULT NULL,
  PRIMARY KEY (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `paperless_applicationconfiguration` VALUES (1,'pdfa-2',3,NULL,NULL,NULL,NULL,0,NULL,11.5,NULL,NULL,'{\"optimize\": 1}','logo/logo.png','Archive of the test',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'{\"TAG:(.*)\": \"\\\\g<1>\"}',NULL,NULL,NULL,'removed',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'removed',NULL,NULL,'workflow_only','removed',NULL);
CREATE TABLE `paperless_mail_mailaccount` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(256) NOT NULL,
  `imap_server` varchar(256) NOT NULL,
  `imap_port` int(10) unsigned DEFAULT NULL,
  `imap_security` smallint(5) unsigned NOT NULL,
  `username` varchar(256) NOT NULL,
  `password` longtext NOT NULL,
  `is_token` tinyint(1) NOT NULL,
  `character_set` varchar(256) NOT NULL,
  `account_type` smallint(5) unsigned NOT NULL,
  `refresh_token` longtext DEFAULT NULL,
  `expiration` datetime(6) DEFAULT NULL,
  `owner_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `name` (`name`),
  KEY `paperless_mail_mailaccount_owner_id_a894e5ee_fk_auth_user_id` (`owner_id`),
  CONSTRAINT `paperless_mail_mailaccount_owner_id_a894e5ee_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`),
  CONSTRAINT `paperless_mail_mailaccount_imap_port_7cad02d2_check` CHECK (`imap_port` >= 0)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `paperless_mail_mailaccount` VALUES (1,'Test mail','mail',3143,1,'box@example.test','removed',0,'UTF-8',1,NULL,NULL,2);
INSERT INTO `paperless_mail_mailaccount` VALUES (2,'Provider','imap.example.test',993,2,'p@example.test','removed',1,'UTF-8',2,'removed','2030-01-01 00:00:00.000000',3);
CREATE TABLE `paperless_mail_mailrule` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(256) NOT NULL,
  `order` smallint(6) NOT NULL,
  `enabled` tinyint(1) NOT NULL,
  `folder` varchar(256) NOT NULL,
  `filter_from` varchar(256) DEFAULT NULL,
  `filter_to` varchar(256) DEFAULT NULL,
  `filter_subject` varchar(256) DEFAULT NULL,
  `filter_body` varchar(256) DEFAULT NULL,
  `filter_attachment_filename_include` varchar(256) DEFAULT NULL,
  `filter_attachment_filename_exclude` varchar(256) DEFAULT NULL,
  `maximum_age` smallint(5) unsigned NOT NULL,
  `attachment_type` smallint(5) unsigned NOT NULL,
  `consumption_scope` smallint(5) unsigned NOT NULL,
  `pdf_layout` smallint(5) unsigned NOT NULL,
  `action` smallint(5) unsigned NOT NULL,
  `action_parameter` varchar(256) DEFAULT NULL,
  `assign_title_from` smallint(5) unsigned NOT NULL,
  `assign_correspondent_from` smallint(5) unsigned NOT NULL,
  `assign_owner_from_rule` tinyint(1) NOT NULL,
  `account_id` int(11) NOT NULL,
  `assign_correspondent_id` int(11) DEFAULT NULL,
  `assign_document_type_id` int(11) DEFAULT NULL,
  `owner_id` int(11) DEFAULT NULL,
  `stop_processing` tinyint(1) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `paperless_mail_mailrule_unique_name_owner` (`name`,`owner_id`),
  KEY `paperless_mail_mailr_account_id_461903f4_fk_paperless` (`account_id`),
  KEY `paperless_mail_mailr_assign_correspondent_d2651486_fk_documents` (`assign_correspondent_id`),
  KEY `paperless_mail_mailr_assign_document_type_cb809476_fk_documents` (`assign_document_type_id`),
  KEY `paperless_mail_mailrule_owner_id_05d1c50f_fk_auth_user_id` (`owner_id`),
  CONSTRAINT `paperless_mail_mailr_account_id_461903f4_fk_paperless` FOREIGN KEY (`account_id`) REFERENCES `paperless_mail_mailaccount` (`id`),
  CONSTRAINT `paperless_mail_mailr_assign_correspondent_d2651486_fk_documents` FOREIGN KEY (`assign_correspondent_id`) REFERENCES `documents_correspondent` (`id`),
  CONSTRAINT `paperless_mail_mailr_assign_document_type_cb809476_fk_documents` FOREIGN KEY (`assign_document_type_id`) REFERENCES `documents_documenttype` (`id`),
  CONSTRAINT `paperless_mail_mailrule_owner_id_05d1c50f_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=6 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `paperless_mail_mailrule` VALUES (1,'Attachments',1,1,'INBOX',NULL,NULL,'Invoice',NULL,NULL,NULL,30,1,1,0,3,'',1,4,1,1,2,2,2,0);
INSERT INTO `paperless_mail_mailrule` VALUES (2,'Rule 2',-2,0,'INBOX','a@example.test',NULL,NULL,NULL,NULL,'*.zip',0,2,2,1,1,'Done',2,1,1,1,NULL,NULL,4,1);
INSERT INTO `paperless_mail_mailrule` VALUES (3,'Rule 3',-3,0,'INBOX','a@example.test',NULL,NULL,NULL,NULL,'*.zip',0,2,3,2,2,'Done',2,1,1,1,NULL,NULL,4,1);
INSERT INTO `paperless_mail_mailrule` VALUES (4,'Rule 4',-4,0,'INBOX','a@example.test',NULL,NULL,NULL,NULL,'*.zip',0,2,3,3,4,'Done',2,1,1,1,NULL,NULL,4,1);
INSERT INTO `paperless_mail_mailrule` VALUES (5,'Rule 5',-5,0,'INBOX','a@example.test',NULL,NULL,NULL,NULL,'*.zip',0,2,3,4,5,'Done',2,1,1,1,NULL,NULL,4,1);
CREATE TABLE `paperless_mail_mailrule_assign_tags` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `mailrule_id` int(11) NOT NULL,
  `tag_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `paperless_mail_mailrule__mailrule_id_tag_id_0960fdac_uniq` (`mailrule_id`,`tag_id`),
  KEY `paperless_mail_mailr_tag_id_4d0ac8d5_fk_documents` (`tag_id`),
  CONSTRAINT `paperless_mail_mailr_mailrule_id_80d0b16c_fk_paperless` FOREIGN KEY (`mailrule_id`) REFERENCES `paperless_mail_mailrule` (`id`),
  CONSTRAINT `paperless_mail_mailr_tag_id_4d0ac8d5_fk_documents` FOREIGN KEY (`tag_id`) REFERENCES `documents_tag` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `paperless_mail_mailrule_assign_tags` VALUES (1,1,2);
CREATE TABLE `paperless_mail_processedmail` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `folder` varchar(256) NOT NULL,
  `uid` varchar(256) NOT NULL,
  `subject` varchar(256) NOT NULL,
  `received` datetime(6) NOT NULL,
  `processed` datetime(6) NOT NULL,
  `status` varchar(256) NOT NULL,
  `error` longtext DEFAULT NULL,
  `owner_id` int(11) DEFAULT NULL,
  `rule_id` int(11) NOT NULL,
  `uid_validity` varchar(64) DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `paperless_mail_processedmail_owner_id_63d8ece4_fk_auth_user_id` (`owner_id`),
  KEY `paperless_mail_proce_rule_id_55bb3322_fk_paperless` (`rule_id`),
  CONSTRAINT `paperless_mail_proce_rule_id_55bb3322_fk_paperless` FOREIGN KEY (`rule_id`) REFERENCES `paperless_mail_mailrule` (`id`),
  CONSTRAINT `paperless_mail_processedmail_owner_id_63d8ece4_fk_auth_user_id` FOREIGN KEY (`owner_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `paperless_mail_processedmail` VALUES (1,'INBOX','2','Invoice 2','2025-12-01 09:00:00.000000','2026-12-26 11:05:33.902522','PROCESSED_WO_CONSUMPTION',NULL,2,1,'1798283132');
INSERT INTO `paperless_mail_processedmail` VALUES (2,'INBOX','1','Invoice 1','2025-12-01 09:00:00.000000','2026-12-26 11:05:42.560292','SUCCESS',NULL,2,1,'1798283132');
CREATE TABLE `socialaccount_socialaccount` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `provider` varchar(200) NOT NULL,
  `uid` varchar(191) NOT NULL,
  `last_login` datetime(6) NOT NULL,
  `date_joined` datetime(6) NOT NULL,
  `extra_data` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL CHECK (json_valid(`extra_data`)),
  `user_id` int(11) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `socialaccount_socialaccount_provider_uid_fc810c6e_uniq` (`provider`,`uid`),
  KEY `socialaccount_socialaccount_user_id_8146e70c_fk_auth_user_id` (`user_id`),
  CONSTRAINT `socialaccount_socialaccount_user_id_8146e70c_fk_auth_user_id` FOREIGN KEY (`user_id`) REFERENCES `auth_user` (`id`)
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
INSERT INTO `socialaccount_socialaccount` VALUES (1,'test','removed','2026-12-26 11:05:44.067359','2026-12-26 11:05:44.067410','{\"userinfo\": {\"name\": \"Kilgore\"}}',8);
CREATE TABLE `socialaccount_socialapp` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `provider` varchar(30) NOT NULL,
  `name` varchar(40) NOT NULL,
  `client_id` varchar(191) NOT NULL,
  `secret` varchar(191) NOT NULL,
  `key` varchar(191) NOT NULL,
  `provider_id` varchar(200) NOT NULL,
  `settings` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL CHECK (json_valid(`settings`)),
  PRIMARY KEY (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci;
