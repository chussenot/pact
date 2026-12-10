-- One row per worker session of run @RUN@: Claude Code's api_request logs, joined
-- to the session through the pact spans that carry pact.run. Columns:
-- agent, session, requests, input, output, cache_read, usd, api_secs.
WITH w AS (SELECT DISTINCT resources_string['pact.agent'] AS agent, resources_string['session.id'] AS sid
           FROM signoz_traces.distributed_signoz_index_v3
           WHERE attributes_string['pact.run'] = '@RUN@' AND resources_string['pact.agent'] LIKE 'w-%'
             -- A session that also ran a non-worker pact command is not one worker's own
             -- (e.g. a shell launched from an orchestrating session): its spend is not this run's.
             AND resources_string['session.id'] NOT IN (
               SELECT DISTINCT resources_string['session.id'] FROM signoz_traces.distributed_signoz_index_v3
               WHERE resources_string['pact.agent'] NOT LIKE 'w-%' AND resources_string['session.id'] != ''))
SELECT w.agent, substring(w.sid, 1, 8), count(),
       sum(l.attributes_number['input_tokens']), sum(l.attributes_number['output_tokens']),
       sum(l.attributes_number['cache_read_tokens']), round(sum(l.attributes_number['cost_usd']), 3),
       round(sum(l.attributes_number['duration_ms']) / 1000, 1)
FROM w JOIN signoz_logs.distributed_logs_v2 l
  ON l.attributes_string['session.id'] = w.sid AND l.attributes_string['event.name'] = 'api_request'
GROUP BY w.agent, w.sid ORDER BY w.agent FORMAT TSV
