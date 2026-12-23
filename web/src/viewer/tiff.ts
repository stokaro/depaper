/**
 * Puts the pictures of a TIFF file into a PDF. Only Safari shows TIFF files, and of a scan with several pages
 * it shows the first one. The viewer shows all of them, with zoom and for printing.
 *
 * Nothing is unpacked here. PDF knows the usual compressions of TIFF, so each part of a picture goes into the
 * PDF as it is, and PDF.js unpacks it in its worker. The file comes from a stranger, so each place, length
 * and number in it can be wrong on purpose.
 */

/** The file is damaged, or it is of a kind that a PDF does not know. */
export class TiffProblem extends Error {}

const names = {
  254: 'kind',
  256: 'width',
  257: 'height',
  258: 'bits',
  259: 'compression',
  262: 'colors',
  266: 'fillOrder',
  273: 'stripPlaces',
  274: 'orientation',
  277: 'samples',
  278: 'rowsPerStrip',
  279: 'stripSizes',
  282: 'resolutionX',
  283: 'resolutionY',
  284: 'planes',
  292: 'faxOptions',
  296: 'resolutionUnit',
  317: 'predictor',
  320: 'palette',
  322: 'tileWidth',
  323: 'tileHeight',
  324: 'tilePlaces',
  325: 'tileSizes',
  338: 'extraSamples',
  339: 'sampleFormat',
  347: 'jpegTables',
} as const;

type TagName = (typeof names)[keyof typeof names];
type Tags = Partial<Record<TagName, number[]>>;

/** Bytes of a value, by the number of its type. The known tags have no other types. */
const sizes: Record<number, number> = { 1: 1, 3: 2, 4: 4, 5: 8, 7: 1 };

/** No real file comes near to these numbers. */
const mostPages = 5000;
const mostValues = 2_000_000;
const mostParts = 200_000;

function readPages(file: Uint8Array): { pages: Tags[]; isLittle: boolean } {
  const view = new DataView(file.buffer, file.byteOffset, file.byteLength);
  const isLittle = view.getUint16(0) === 0x4949;
  if (!isLittle && view.getUint16(0) !== 0x4d4d) throw new TiffProblem('this is no TIFF file');
  const short = (at: number) => view.getUint16(at, isLittle);
  const long = (at: number) => view.getUint32(at, isLittle);
  if (short(2) !== 42) throw new TiffProblem('this form of TIFF is not known');

  let values = 0;
  const readValues = (at: number): number[] => {
    const type = short(at + 2);
    const size = sizes[type] ?? 0;
    const count = long(at + 4);
    values += count;
    if (!size || values > mostValues) throw new TiffProblem('a list has a wrong type or length');
    const start = count * size > 4 ? long(at + 8) : at + 8;
    return Array.from({ length: count }, (_, index) => {
      const place = start + index * size;
      if (type === 3) return short(place);
      if (type === 4) return long(place);
      if (type === 5) return long(place) / long(place + 4);
      return view.getUint8(place);
    });
  };

  const pages: Tags[] = [];
  const seen = new Set<number>();
  for (let at = long(4); at !== 0; ) {
    if (seen.has(at) || seen.size === mostPages) throw new TiffProblem('the pages have no end');
    seen.add(at);
    const count = short(at);
    const page: Tags = {};
    for (let entry = at + 2; entry < at + 2 + count * 12; entry += 12) {
      const name = names[short(entry) as keyof typeof names];
      if (name) page[name] = readValues(entry);
    }
    // Not a small picture of another page, and not a mask.
    if (((page.kind?.[0] ?? 0) & 0b101) === 0) pages.push(page);
    at = long(at + 2 + count * 12);
  }
  if (!pages.length) throw new TiffProblem('there is no page');
  return { pages, isLittle };
}

function joined(parts: Uint8Array[]): Uint8Array<ArrayBuffer> {
  const whole = new Uint8Array(parts.reduce((sum, { length }) => sum + length, 0));
  let at = 0;
  for (const part of parts) {
    whole.set(part, at);
    at += part.length;
  }
  return whole;
}

/** Collects the objects of a PDF and their places. */
class PdfWriter {
  private readonly encoder = new TextEncoder();
  private readonly parts: Uint8Array[] = [];
  private readonly places: number[] = [];
  private length = 0;

  constructor() {
    this.write('%PDF-1.7\n');
  }

  private write(part: string | Uint8Array): void {
    const content = typeof part === 'string' ? this.encoder.encode(part) : part;
    this.parts.push(content);
    this.length += content.length;
  }

  /** The number of an object that is written later. */
  reserve(): number {
    return this.places.push(0);
  }

  put(object: string, number = this.reserve()): string {
    this.places[number - 1] = this.length;
    this.write(`${number} 0 obj\n${object}\nendobj\n`);
    return `${number} 0 R`;
  }

  putStream(entries: string, content: string | Uint8Array): string {
    const number = this.reserve();
    const stream = typeof content === 'string' ? this.encoder.encode(content) : content;
    this.places[number - 1] = this.length;
    this.write(`${number} 0 obj\n<< ${entries} /Length ${stream.length} >>\nstream\n`);
    this.write(stream);
    this.write('\nendstream\nendobj\n');
    return `${number} 0 R`;
  }

  finish(root: string): Uint8Array<ArrayBuffer> {
    const start = this.length;
    const rows = this.places.map((place) => `${String(place).padStart(10, '0')} 00000 n \n`);
    this.write(`xref\n0 ${rows.length + 1}\n0000000000 65535 f \n${rows.join('')}`);
    this.write(`trailer\n<< /Size ${rows.length + 1} /Root ${root} >>\nstartxref\n${start}\n%%EOF\n`);
    return joined(this.parts);
  }
}

function turnBits(content: Uint8Array): Uint8Array {
  return content.map((byte) => {
    let turned = 0;
    for (let bit = 0; bit < 8; bit += 1) turned |= ((byte >> bit) & 1) << (7 - bit);
    return turned;
  });
}

/** PDF wants the higher byte first. */
const swapBytes = (content: Uint8Array) => content.map((_, index) => content[index ^ 1] ?? 0);

/** Where the first row and the first column are, as a movement of a page with this width and height. */
const orientations: Record<number, (w: number, h: number) => number[]> = {
  1: () => [1, 0, 0, 1, 0, 0],
  2: (w) => [-1, 0, 0, 1, w, 0],
  3: (w, h) => [-1, 0, 0, -1, w, h],
  4: (_, h) => [1, 0, 0, -1, 0, h],
  5: (w, h) => [0, -1, -1, 0, h, w],
  6: (w) => [0, -1, 1, 0, 0, w],
  7: () => [0, 1, 1, 0, 0, 0],
  8: (_, h) => [0, 1, -1, 0, h, 0],
};

/** The names of the color spaces, and how many values a dot has in them. */
const colorSpaces: Record<number, [name: string, values: number]> = {
  0: ['/DeviceGray', 1],
  1: ['/DeviceGray', 1],
  2: ['/DeviceRGB', 3],
  3: ['/DeviceRGB', 1],
  5: ['/DeviceCMYK', 4],
  6: ['/DeviceRGB', 3],
};

const jpeg = 7;

class TiffPage {
  readonly width: number;
  readonly height: number;
  readonly bits: number;
  readonly samples: number;
  readonly compression: number;
  readonly colors: number;
  private readonly tags: Tags;
  private readonly pdf: PdfWriter;

  constructor(tags: Tags, pdf: PdfWriter) {
    this.tags = tags;
    this.pdf = pdf;
    this.width = this.one('width', 0);
    this.height = this.one('height', 0);
    this.bits = this.one('bits', 1);
    this.samples = this.one('samples', 1);
    this.compression = this.one('compression', 1);
    this.colors = this.one('colors', 0);
    const isKnown =
      this.width > 0 &&
      this.height > 0 &&
      [1, 2, 4, 8, 16].includes(this.bits) &&
      this.list('bits').every((bits) => bits === this.bits) &&
      (this.samples === 1 || this.one('planes', 1) === 1) &&
      this.one('sampleFormat', 1) === 1 &&
      this.one('predictor', 1) <= 2 &&
      (this.colors !== 6 || this.compression === jpeg);
    if (!isKnown) throw new TiffProblem('a page has a rare form');
  }

  list(name: TagName): number[] {
    return this.tags[name] ?? [];
  }

  one(name: TagName, standard: number): number {
    return this.list(name)[0] ?? standard;
  }

  colorSpace(): string {
    const { bits, samples, colors } = this;
    const [base, values] = colorSpaces[colors] ?? ['', 0];
    const extra = samples - values;
    if (!base || extra < 0 || (extra > 0 && (this.compression === jpeg || colors === 3))) {
      throw new TiffProblem('the colors are not known');
    }
    if (colors === 3) return this.palette(base, 1 << bits);
    return extra ? this.withExtraValues(base, values, extra) : base;
  }

  private palette(base: string, size: number): string {
    const values = this.list('palette');
    if (this.bits > 8 || values.length < size * 3) throw new TiffProblem('the palette is too short');
    // First all red values, then all green ones, then all blue ones, with two bytes each.
    const colors = Array.from({ length: size * 3 }, (_, index) => {
      const value = (values[(index % 3) * size + Math.floor(index / 3)] ?? 0) >> 8;
      return value.toString(16).padStart(2, '0');
    });
    return `[/Indexed ${base} ${size - 1} <${colors.join('')}>]`;
  }

  /** Lays a picture with transparent places on white paper. Other extra values only go away. */
  private withExtraValues(base: string, values: number, extra: number): string {
    const kind = extra === 1 ? this.one('extraSamples', 0) : 0;
    const onPaper = ['', '1 add 1 index sub', '1 sub 1 index mul 1 add'][kind];
    const steps = onPaper ? `${values + 1} -1 roll ${onPaper} ${values + 1} 1 roll `.repeat(values) : '';
    const range = (count: number) => '0 1 '.repeat(count);
    const rule = this.pdf.putStream(
      `/FunctionType 4 /Domain [${range(this.samples)}] /Range [${range(values)}]`,
      `{ ${steps}${'pop '.repeat(extra)}}`,
    );
    const colorants = Array.from({ length: this.samples }, (_, index) => `/S${index}`);
    return `[/DeviceN [${colorants.join(' ')}] ${base} ${rule}]`;
  }

  /** What unpacks a part of the picture with this many columns and rows. */
  filter(columns: number, rows: number): string {
    const fax = (k: number, more = '') =>
      `/Filter /CCITTFaxDecode /DecodeParms << /K ${k} /Columns ${columns} /Rows ${rows} /BlackIs1 true ` +
      `/EndOfBlock false ${more} >>`;
    const hasDifferences = this.one('predictor', 1) === 2;
    const differences =
      `/DecodeParms << /Predictor 2 /Colors ${this.samples} /BitsPerComponent ${this.bits} ` +
      `/Columns ${columns} >>`;
    const filters: Record<number, string> = {
      1: '',
      2: fax(0, '/EncodedByteAlign true'),
      3: fax(this.one('faxOptions', 0) & 1),
      4: fax(-1),
      5: `/Filter /LZWDecode ${hasDifferences ? differences : ''}`,
      [jpeg]: `/Filter /DCTDecode /DecodeParms << /ColorTransform ${this.colors === 6 ? 1 : 0} >>`,
      8: `/Filter /FlateDecode ${hasDifferences ? differences : ''}`,
      32773: '/Filter /RunLengthDecode',
    };
    const filter = filters[this.compression === 32946 ? 8 : this.compression];
    if (filter === undefined) throw new TiffProblem(`the compression ${this.compression} is not known`);
    return filter;
  }

  /** The form in which a PDF takes the bytes of a part. */
  content(part: Uint8Array, isLittle: boolean): Uint8Array {
    const { compression } = this;
    if (this.bits === 16 && isLittle) {
      if (compression !== 1) throw new TiffProblem('the bytes have another order');
      return swapBytes(part);
    }
    if (compression === 5 && part[0] === 0 && (part[1] ?? 0) & 1) {
      throw new TiffProblem('the oldest form of LZW is not known');
    }
    // The parts share the tables, which stand between the marks for a begin and an end.
    const tables = Uint8Array.from(this.list('jpegTables')).subarray(2, -2);
    if (compression === jpeg) return joined([part.subarray(0, 2), tables, part.subarray(2)]);
    return this.one('fillOrder', 1) === 2 && compression < 5 ? turnBits(part) : part;
  }
}

function addPage(
  page: TiffPage,
  pdf: PdfWriter,
  parent: string,
  read: (at: number, size: number) => Uint8Array,
) {
  const { width, height } = page;
  const isTiled = page.list('tilePlaces').length > 0;
  const partWidth = isTiled ? page.one('tileWidth', 0) : width;
  const partHeight = isTiled ? page.one('tileHeight', 0) : Math.min(page.one('rowsPerStrip', height), height);
  const places = page.list(isTiled ? 'tilePlaces' : 'stripPlaces');
  const lengths = page.list(isTiled ? 'tileSizes' : 'stripSizes');
  const [across, down] = [Math.ceil(width / partWidth), Math.ceil(height / partHeight)];
  if (!(across * down <= Math.min(places.length, lengths.length))) throw new TiffProblem('a part is missing');

  // All parts use the same object, because a palette is long.
  const space = pdf.put(page.colorSpace());
  const parts = Array.from({ length: across * down }, (_, index) => {
    const top = Math.floor(index / across) * partHeight;
    const rows = isTiled ? partHeight : Math.min(partHeight, height - top);
    const picture = pdf.putStream(
      `/Type /XObject /Subtype /Image /Width ${partWidth} /Height ${rows} /ColorSpace ${space} ` +
        `/BitsPerComponent ${page.bits} ${page.colors === 0 ? '/Decode [1 0]' : ''} ` +
        page.filter(partWidth, rows),
      read(places[index] ?? 0, lengths[index] ?? 0),
    );
    const place = `${partWidth} 0 0 ${rows} ${(index % across) * partWidth} ${height - top - rows} cm`;
    return { picture, draw: `q ${place} /P${index} Do Q` };
  });

  // Dots for each inch. A wrong value would make a page that is too large or too small to see.
  const unit = page.one('resolutionUnit', 2) === 3 ? 2.54 : 1;
  const points = (dots: number) => (dots * unit >= 30 && dots * unit <= 4800 ? 72 / (dots * unit) : 1);
  const [x, y] = [points(page.one('resolutionX', 0)), points(page.one('resolutionY', 0))];
  // A page of a PDF has at most 14,400 points.
  const fit = Math.min(1, 14_400 / Math.max(width * x, height * y));
  const paper: [number, number] = [width * x * fit, height * y * fit];
  const orientation = page.one('orientation', 1);
  const isTurned = orientation >= 5 && orientation <= 8;
  const move = (orientations[orientation] ?? (() => [1, 0, 0, 1, 0, 0]))(...paper);
  const draw = parts.map((part) => part.draw).join('\n');
  // Where two parts meet, a little of the paper would shine through as a thin line. So a copy lies below,
  // and its lines are at other places.
  const below = parts.length > 1 ? `q 1 0 0 1 0 -6 cm\n${draw}\nQ` : '';
  const content = pdf.putStream(
    '',
    `${move.join(' ')} cm\n${x * fit} 0 0 ${y * fit} 0 0 cm\n0 0 ${width} ${height} re W n\n${below}\n${draw}`,
  );
  const pictures = parts.map(({ picture }, index) => `/P${index} ${picture}`).join(' ');
  return pdf.put(
    `<< /Type /Page /Parent ${parent} /MediaBox [0 0 ${(isTurned ? paper.toReversed() : paper).join(' ')}] ` +
      `/Contents ${content} /Resources << /XObject << ${pictures} >> >> >>`,
  );
}

export function pdfFromTiff(file: Uint8Array): Uint8Array<ArrayBuffer> {
  try {
    const { pages, isLittle } = readPages(file);
    const pdf = new PdfWriter();
    const tree = pdf.reserve();
    // Parts do not share bytes, and only the short tables of JPEG are repeated. Without a limit, a small file
    // could become a PDF without end.
    let left = 2 * file.length + 1_000_000;
    let parts = 0;
    const kids = pages.map((tags) => {
      const page = new TiffPage(tags, pdf);
      return addPage(page, pdf, `${tree} 0 R`, (at, size) => {
        parts += 1;
        if (!size || at + size > file.length || parts > mostParts) {
          throw new TiffProblem('a part has a wrong place or length');
        }
        const content = page.content(file.subarray(at, at + size), isLittle);
        left -= content.length;
        if (left < 0) throw new TiffProblem('the parts are larger than the file');
        return content;
      });
    });
    const parent = pdf.put(`<< /Type /Pages /Count ${kids.length} /Kids [${kids.join(' ')}] >>`, tree);
    return pdf.finish(pdf.put(`<< /Type /Catalog /Pages ${parent} >>`));
  } catch (error) {
    if (error instanceof RangeError) throw new TiffProblem('a place is outside of the file');
    throw error;
  }
}
