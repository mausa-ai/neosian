SELECT EXISTS (SELECT FROM {{schema}}.record_search_turns WHERE NOT done) AS waiting
