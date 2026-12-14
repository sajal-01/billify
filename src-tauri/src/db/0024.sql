-- Migration 0024: P11 follow-up — index the target side of line links.
--
-- Conversions are looked up by source line (remaining quantity) and by target
-- line (lineage display). 0021 indexed only source_line_id; this adds the
-- matching target index required by P11 task 1.

CREATE INDEX idx_document_line_links_target
    ON document_line_links(target_line_id);

UPDATE app_meta SET value = '24' WHERE key = 'schema_version';
