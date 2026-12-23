import type { Translate } from '../../i18n/locales';
import type { DatabaseBackend, DatabaseSource } from '../../features/auth/types';

/** Display name for a database backend (setup wizard, admin panel). */
export const backendLabel = (t: Translate, backend: DatabaseBackend): string =>
  t(backend === 'postgres' ? 'databasePostgres' : 'databaseSqlite');

/** Where the database selection came from: env, config file, default. */
export const sourceLabel = (t: Translate, source: DatabaseSource): string =>
  t(source === 'env' ? 'dbSourceEnv' : source === 'config' ? 'dbSourceConfig' : 'dbSourceDefault');
