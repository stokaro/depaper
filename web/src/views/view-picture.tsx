import { useEffect, useState } from 'react';

type PictureOf = typeof import('./pictures.ts')['pictureOf'];
/** The pictures come after the start of the interface, and the space for one is there before. */
let known: PictureOf | undefined;

/** The sign of a saved view. The name of the view stands beside it. */
export function ViewPicture({ name }: { name: string }) {
  const [pictureOf, setPictureOf] = useState(() => known);
  useEffect(() => {
    if (pictureOf) return;
    let isWanted = true;
    import('./pictures.ts').then(
      (loaded) => {
        known = loaded.pictureOf;
        if (isWanted) setPictureOf(() => loaded.pictureOf);
      },
      // The name says enough without a picture.
      () => {},
    );
    return () => {
      isWanted = false;
    };
  }, [pictureOf]);
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="square"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {pictureOf && <path d={pictureOf(name)} />}
    </svg>
  );
}
