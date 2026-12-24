import { useCallback, useState } from 'react';
import type { TablePaginationConfig } from 'antd/es/table/interface';
import type { Translate } from '../../i18n/locales';

/** Page-size choices offered by every dashboard table. */
export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

/**
 * Shared table pagination state + Ant Design props, so every table
 * (client- or server-paginated) offers the same page-size changer
 * and localized total. For server tables pass the server `total` to
 * `paginationProps` and feed `page`/`pageSize` into the query hook;
 * for client tables omit `total` and Ant Design counts the rows.
 * Changing the page size returns to the first page.
 */
export function useTablePagination(t: Translate, defaultPageSize = 20) {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(defaultPageSize);

  const resetPage = useCallback(() => setPage(1), []);

  const paginationProps = useCallback(
    (total?: number): TablePaginationConfig => ({
      current: page,
      pageSize,
      ...(total === undefined ? {} : { total }),
      pageSizeOptions: PAGE_SIZE_OPTIONS,
      showSizeChanger: true,
      showTotal: (n) => t('paginationTotal', { total: n }),
      onChange: (nextPage, nextPageSize) => {
        if (nextPageSize !== pageSize) {
          setPageSize(nextPageSize);
          setPage(1);
        } else {
          setPage(nextPage);
        }
      },
    }),
    [page, pageSize, t],
  );

  return { page, pageSize, setPage, resetPage, paginationProps };
}
