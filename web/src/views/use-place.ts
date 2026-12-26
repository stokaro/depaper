import { type NavigateOptions, useLocation, useSearchParams } from 'react-router';

/** Where a list of documents is: the plain list, or the one of a saved view. */
export interface ListPlace {
  /** The filters, the order and the page, also if they come from a saved view. */
  address: URLSearchParams;
  setAddress: (change: (address: URLSearchParams) => URLSearchParams, options?: NavigateOptions) => void;
  /** What a document remembers of this list. */
  list: string;
  path: string;
}

/** The list without a saved view. Its address has everything. */
export function usePlainPlace(): ListPlace {
  const [address, setAddress] = useSearchParams();
  const { search: list } = useLocation();
  return { address, setAddress, list, path: '/documents' };
}
