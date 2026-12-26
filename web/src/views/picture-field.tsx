import { useState } from 'react';
import { ListBox, ListBoxItem } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import { pictureTexts } from './picture-names.ts';
import { type PictureName, pictureNames } from './pictures.ts';
import { ViewPicture } from './view-picture.tsx';
import styles from './views.module.css';

/** The arrow keys go through the pictures. Each one has a name for somebody who cannot see it. */
export function PictureField({
  value,
  onChange,
}: {
  value: PictureName;
  onChange: (name: PictureName) => void;
}) {
  const { text } = useLanguage();
  // A page can have many of these fields, and each one has all pictures.
  const [isUnfolded, setUnfolded] = useState(false);
  return (
    <details className={styles.folded} onToggle={({ currentTarget }) => setUnfolded(currentTarget.open)}>
      <summary>
        <span>
          {text('picture-is', { name: text(pictureTexts[value]) })}
          <ViewPicture name={value} />
        </span>
      </summary>
      {isUnfolded && (
        <ListBox
          aria-label={text('picture')}
          layout="grid"
          className={styles.pictures ?? ''}
          selectionMode="single"
          disallowEmptySelection
          selectedKeys={[value]}
          onSelectionChange={(keys) => {
            const [next] = keys === 'all' ? [] : keys;
            if (next) onChange(next as PictureName);
          }}
        >
          {pictureNames.map((name) => (
            <ListBoxItem
              key={name}
              id={name}
              textValue={text(pictureTexts[name])}
              aria-label={text(pictureTexts[name])}
              className={styles.picture ?? ''}
            >
              <ViewPicture name={name} />
            </ListBoxItem>
          ))}
        </ListBox>
      )}
    </details>
  );
}
