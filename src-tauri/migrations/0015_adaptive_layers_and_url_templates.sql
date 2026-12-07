-- Extend site_profiles for L0-L9 adaptive layer tracking, learned image URL templates,
-- expiring-token flag, detected HTML encoding, and regional Accept-Language.

ALTER TABLE site_profiles ADD COLUMN winning_layer TEXT;
ALTER TABLE site_profiles ADD COLUMN image_url_template_json TEXT;
ALTER TABLE site_profiles ADD COLUMN has_signed_urls INTEGER NOT NULL DEFAULT 0;
ALTER TABLE site_profiles ADD COLUMN preferred_encoding TEXT;
ALTER TABLE site_profiles ADD COLUMN accept_language TEXT;
