-- The format of each unit's facts (FACTS_VERSION), so that the worker finds those an older one computed. The rows
-- already there are of the first.
alter table transit_facts add column version integer not null default 1;
