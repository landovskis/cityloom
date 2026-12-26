-- The role Temporal connects with, and no way for it into the site's database. Run once by the owner, as `postgres`, on
-- the site's database, with the password in the environment variable TEMPORAL_PASSWORD, which keeps it off the command
-- line:
--   psql -v ON_ERROR_STOP=1 -h <host> -p <port> -U postgres -d <site database> -f deploy/temporal/role.sql
\getenv password TEMPORAL_PASSWORD
-- For this session only: the server must log neither statement below that holds the password, run or failed.
set log_statement = 'none';
set log_min_error_statement = panic;
set log_min_duration_statement = -1;
-- The limit keeps Temporal from using up the connections of the Postgres the site shares.
create role temporal login createdb connection limit 40 password :'password';
revoke connect on database :"DBNAME" from public;
