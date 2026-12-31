-- Scripts com nome, além de setup/run/archive: o usuário os dispara quando quiser, pelo dock.
ALTER TABLE repositories ADD COLUMN named_scripts TEXT NOT NULL DEFAULT '[]'; -- json array
