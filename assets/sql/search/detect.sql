-- Return no data fields. The command count says none (0), incomplete (1)
-- or the marker and the three tables, all readable (2).
WITH members AS (
    SELECT count(*) AS found, count(*) FILTER (WHERE has_table_privilege(oid, 'SELECT')) AS readable
    FROM pg_catalog.pg_class
    WHERE oid IN (to_regclass('{{schema}}.neosian_record_search'),
                  to_regclass('{{schema}}.record_search_turns'),
                  to_regclass('{{schema}}.record_search'),
                  to_regclass('{{schema}}.record_search_blocks'))
)
SELECT FROM members WHERE found > 0
UNION ALL
SELECT FROM members WHERE readable = 4
