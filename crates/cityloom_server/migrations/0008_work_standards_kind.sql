-- A project's standards profile is a record too (CLM-113): kind 'standards', its key `current` (bare: the first project's) or `<project>:current`. Existing rows are untouched.
alter table work drop constraint work_kind_check;
alter table work add constraint work_kind_check check (kind in ('street', 'junction', 'rule', 'area', 'project', 'milestone', 'presentation', 'photo', 'standards'));
