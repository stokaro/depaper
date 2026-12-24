import { createContext, type ReactNode, use } from 'react';

const isOfUser = createContext(false);

/** The labels of the fields in here are names that a user has given. Each one can have another direction. */
export const UserLabels = ({ children }: { children: ReactNode }) => (
  <isOfUser.Provider value={true}>{children}</isOfUser.Provider>
);

/** The words in the label of a field. */
export const LabelText = ({ children }: { children: string }) =>
  use(isOfUser) ? <bdi>{children}</bdi> : children;
