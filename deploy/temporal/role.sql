-- The role Temporal connects with, and no way for it into the site's database. Run once by the owner, as `postgres`, on
-- the site's database, with the password in the environment (TEMPORAL_PASSWORD, kept off the command line) or in
-- `-v password=...`:
--   psql -v ON_ERROR_STOP=1 -h <host> -p <port> -U postgres -d <site database> -f deploy/temporal/role.sql
\getenv password TEMPORAL_PASSWORD
create role temporal login createdb password :'password';
revoke connect on database :"DBNAME" from public;
