/**
 * 世界有名的颜色（ADR-015 §5）。
 *
 * 一个名字只给**一个**色值：同一个名字流传两个色号时（比如蒂芙尼蓝有 #0ABAB5 与
 * #81D8D0），这里取有出处的那一个，并在 note 里写清它是什么。两个都给等于让用户自己猜。
 *
 * 全部是 sRGB 值——屏幕上取到的颜色也是 sRGB 合成值，两边同一个坐标系才能对照（ADR-015 §3）。
 *
 * 这里不建词典键（ADR-020 §3.2 的同一套理由）：26 条名字与出处是**数据**，不是界面骨架，
 * 拆到 `zh.ts` / `en.ts` 里会变成 78 条只在取色窗出现的键。所以中英并列写在条目上，
 * 出口由下面三个函数按当前语言挑一个。
 */
import { locale } from '../i18n'

export interface FamousColor {
  /** 中文名 */
  name: string
  /** 英文名。也是英文界面下显示的名字 */
  en: string
  hex: string
  /** 一句出处。显示在选中之后的预览里，不进色块 */
  note: string
  /** `note` 的英文版 */
  noteEn: string
}

export interface ColorGroup {
  title: string
  titleEn: string
  colors: FamousColor[]
}

export const FAMOUS_COLORS: ColorGroup[] = [
  {
    title: '品牌',
    titleEn: 'Brands',
    colors: [
      {
        name: '蒂芙尼蓝',
        en: 'Tiffany Blue',
        hex: '#0ABAB5',
        note: '蒂芙尼礼盒的蓝，潘通 1837 号色。',
        noteEn: 'The blue of the Tiffany box; Pantone 1837.',
      },
      {
        name: '爱马仕橙',
        en: 'Hermès Orange',
        hex: '#F37021',
        note: '爱马仕包装盒与丝带的橙。',
        noteEn: 'The orange of Hermès boxes and ribbons.',
      },
      {
        name: '可乐红',
        en: 'Coca-Cola Red',
        hex: '#F40009',
        note: '可口可乐罐与招牌的红。',
        noteEn: 'The red of Coca-Cola cans and signs.',
      },
      {
        name: '法拉利红',
        en: 'Rosso Corsa',
        hex: '#D40000',
        note: '意大利赛车的国色，法拉利一直用它。',
        noteEn: "Italy's racing red; Ferrari has used it ever since.",
      },
      {
        name: '星巴克绿',
        en: 'Starbucks Green',
        hex: '#00704A',
        note: '星巴克标志的深绿。',
        noteEn: 'The deep green of the Starbucks logo.',
      },
      {
        name: '宜家蓝',
        en: 'IKEA Blue',
        hex: '#0058A3',
        note: '宜家标志与卖场外墙的蓝。',
        noteEn: 'The blue of the IKEA logo and store walls.',
      },
      {
        name: '微信绿',
        en: 'WeChat Green',
        hex: '#07C160',
        note: '微信气泡与图标的绿。',
        noteEn: 'The green of WeChat bubbles and icons.',
      },
      {
        name: '脸书蓝',
        en: 'Facebook Blue',
        hex: '#1877F2',
        note: 'Facebook 标志的蓝。',
        noteEn: 'The blue of the Facebook logo.',
      },
    ],
  },
  {
    title: '颜料',
    titleEn: 'Pigments',
    colors: [
      {
        name: '克莱因蓝',
        en: 'International Klein Blue',
        hex: '#002FA7',
        note: '伊夫·克莱因 1960 年注册的群青，只用这一种蓝作画。',
        noteEn: 'Ultramarine registered by Yves Klein in 1960; he painted in this blue alone.',
      },
      {
        name: '群青',
        en: 'Ultramarine',
        hex: '#120A8F',
        note: '文艺复兴画天上的蓝，青金石磨成，曾比黄金贵。',
        noteEn: 'The blue of Renaissance skies, ground from lapis lazuli — once dearer than gold.',
      },
      {
        name: '埃及蓝',
        en: 'Egyptian Blue',
        hex: '#1034A6',
        note: '已知最早的人工颜料，古埃及墓室与壁画用它。',
        noteEn: 'The earliest known synthetic pigment, used in Egyptian tombs and frescoes.',
      },
      {
        name: '印度黄',
        en: 'Indian Yellow',
        hex: '#E3A857',
        note: '据记载用牛尿制成，19 世纪被禁。',
        noteEn: 'Reported to have been made from cow urine; banned in the 19th century.',
      },
      {
        name: '木乃伊棕',
        en: 'Mummy Brown',
        hex: '#8A6B4E',
        note: '19 世纪真的用木乃伊磨成的颜料，后停产。',
        noteEn: 'A 19th-century pigment literally ground from mummies; later discontinued.',
      },
      {
        name: '凡戴克棕',
        en: 'Van Dyke Brown',
        hex: '#664228',
        note: '凡戴克与鲁本斯爱用的透明棕。',
        noteEn: 'The transparent brown favored by Van Dyck and Rubens.',
      },
      {
        name: '赭石',
        en: 'Ochre',
        hex: '#CC7722',
        note: '最早的颜料之一，洞穴壁画就在用。',
        noteEn: 'One of the oldest pigments; cave painters already used it.',
      },
      {
        name: '那不勒斯黄',
        en: 'Naples Yellow',
        hex: '#FADA5E',
        note: '铅锑黄，巴洛克画天空与肤色常用。',
        noteEn: 'Lead antimony yellow, common in Baroque skies and flesh tones.',
      },
    ],
  },
  {
    title: '年度色',
    titleEn: 'Colors of the Year',
    colors: [
      {
        name: '非凡洋红',
        en: 'Viva Magenta',
        hex: '#BE3455',
        note: '潘通 2023 年度色。',
        noteEn: 'Pantone Color of the Year 2023.',
      },
      {
        name: '长春花蓝',
        en: 'Very Peri',
        hex: '#6667AB',
        note: '潘通 2022 年度色。',
        noteEn: 'Pantone Color of the Year 2022.',
      },
      {
        name: '经典蓝',
        en: 'Classic Blue',
        hex: '#0F4C81',
        note: '潘通 2020 年度色。',
        noteEn: 'Pantone Color of the Year 2020.',
      },
      {
        name: '紫外光',
        en: 'Ultra Violet',
        hex: '#5F4B8B',
        note: '潘通 2018 年度色。',
        noteEn: 'Pantone Color of the Year 2018.',
      },
      {
        name: '玛萨拉酒红',
        en: 'Marsala',
        hex: '#955251',
        note: '潘通 2015 年度色。',
        noteEn: 'Pantone Color of the Year 2015.',
      },
      {
        name: '448C',
        en: 'Pantone 448 C',
        hex: '#4A412A',
        note: '被调查评为「世界最丑的颜色」，澳大利亚香烟包装强制使用。',
        noteEn: "Voted the world's ugliest color in a survey; mandatory on Australian cigarette packs.",
      },
    ],
  },
  {
    title: '学府',
    titleEn: 'Universities',
    colors: [
      {
        name: '牛津蓝',
        en: 'Oxford Blue',
        hex: '#002147',
        note: '牛津大学校色。',
        noteEn: 'The color of the University of Oxford.',
      },
      {
        name: '剑桥蓝',
        en: 'Cambridge Blue',
        hex: '#A3C1AD',
        note: '剑桥大学赛艇队的浅蓝。',
        noteEn: 'The light blue of the Cambridge rowing team.',
      },
      {
        name: '哈佛绯红',
        en: 'Harvard Crimson',
        hex: '#A51C30',
        note: '哈佛大学校色。',
        noteEn: 'The color of Harvard University.',
      },
      {
        name: '耶鲁蓝',
        en: 'Yale Blue',
        hex: '#00356B',
        note: '耶鲁大学校色。',
        noteEn: 'The color of Yale University.',
      },
    ],
  },
]

/** 色名：中文界面读中文名，英文界面读英文名（`蒂芙尼蓝` ↔ `Tiffany Blue`）。 */
export const colorName = (color: FamousColor) => (locale.value === 'en' ? color.en : color.name)

/** 出处那一句。 */
export const colorNote = (color: FamousColor) => (locale.value === 'en' ? color.noteEn : color.note)

/** 分组标题（`品牌` ↔ `Brands`）。 */
export const groupTitle = (group: ColorGroup) => (locale.value === 'en' ? group.titleEn : group.title)
