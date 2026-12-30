-- A project's presentation and its photos are records too: kinds 'presentation' (key `current`, or `<project>:current`) and 'photo' (key `<photo id>`, or `<project>:<photo id>`). Existing rows are untouched.
alter table work drop constraint work_kind_check;
alter table work add constraint work_kind_check check (kind in ('street', 'junction', 'rule', 'area', 'project', 'milestone', 'presentation', 'photo'));
