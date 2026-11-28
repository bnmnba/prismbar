/**
 * 世界有名的颜色（ADR-015 §5）。
 *
 * 一个名字只给**一个**色值：同一个名字流传两个色号时（比如蒂芙尼蓝有 #0ABAB5 与
 * #81D8D0），这里取有出处的那一个，并在 note 里写清它是什么。两个都给等于让用户自己猜。
 *
 * 全部是 sRGB 值——屏幕上取到的颜色也是 sRGB 合成值，两边同一个坐标系才能对照（ADR-015 §3）。
 */

export interface FamousColor {
  name: string
  en: string
  hex: string
  /** 一句出处。显示在选中之后的预览里，不进色块 */
  note: string
}

export interface ColorGroup {
  title: string
  colors: FamousColor[]
}

export const FAMOUS_COLORS: ColorGroup[] = [
  {
    title: '品牌',
    colors: [
      {
        name: '蒂芙尼蓝',
        en: 'Tiffany Blue',
        hex: '#0ABAB5',
        note: '蒂芙尼礼盒的蓝，潘通 1837 号色。',
      },
      {
        name: '爱马仕橙',
        en: 'Hermès Orange',
        hex: '#F37021',
        note: '爱马仕包装盒与丝带的橙。',
      },
      {
        name: '可乐红',
        en: 'Coca-Cola Red',
        hex: '#F40009',
        note: '可口可乐罐与招牌的红。',
      },
      {
        name: '法拉利红',
        en: 'Rosso Corsa',
        hex: '#D40000',
        note: '意大利赛车的国色，法拉利一直用它。',
      },
      {
        name: '星巴克绿',
        en: 'Starbucks Green',
        hex: '#00704A',
        note: '星巴克标志的深绿。',
      },
      {
        name: '宜家蓝',
        en: 'IKEA Blue',
        hex: '#0058A3',
        note: '宜家标志与卖场外墙的蓝。',
      },
      {
        name: '微信绿',
        en: 'WeChat Green',
        hex: '#07C160',
        note: '微信气泡与图标的绿。',
      },
      {
        name: '脸书蓝',
        en: 'Facebook Blue',
        hex: '#1877F2',
        note: 'Facebook 标志的蓝。',
      },
    ],
  },
  {
    title: '颜料',
    colors: [
      {
        name: '克莱因蓝',
        en: 'International Klein Blue',
        hex: '#002FA7',
        note: '伊夫·克莱因 1960 年注册的群青，只用这一种蓝作画。',
      },
      {
        name: '群青',
        en: 'Ultramarine',
        hex: '#120A8F',
        note: '文艺复兴画天上的蓝，青金石磨成，曾比黄金贵。',
      },
      {
        name: '埃及蓝',
        en: 'Egyptian Blue',
        hex: '#1034A6',
        note: '已知最早的人工颜料，古埃及墓室与壁画用它。',
      },
      {
        name: '印度黄',
        en: 'Indian Yellow',
        hex: '#E3A857',
        note: '据记载用牛尿制成，19 世纪被禁。',
      },
      {
        name: '木乃伊棕',
        en: 'Mummy Brown',
        hex: '#8A6B4E',
        note: '19 世纪真的用木乃伊磨成的颜料，后停产。',
      },
      {
        name: '凡戴克棕',
        en: 'Van Dyke Brown',
        hex: '#664228',
        note: '凡戴克与鲁本斯爱用的透明棕。',
      },
      {
        name: '赭石',
        en: 'Ochre',
        hex: '#CC7722',
        note: '最早的颜料之一，洞穴壁画就在用。',
      },
      {
        name: '那不勒斯黄',
        en: 'Naples Yellow',
        hex: '#FADA5E',
        note: '铅锑黄，巴洛克画天空与肤色常用。',
      },
    ],
  },
  {
    title: '年度色',
    colors: [
      {
        name: '非凡洋红',
        en: 'Viva Magenta',
        hex: '#BE3455',
        note: '潘通 2023 年度色。',
      },
      {
        name: '长春花蓝',
        en: 'Very Peri',
        hex: '#6667AB',
        note: '潘通 2022 年度色。',
      },
      {
        name: '经典蓝',
        en: 'Classic Blue',
        hex: '#0F4C81',
        note: '潘通 2020 年度色。',
      },
      {
        name: '紫外光',
        en: 'Ultra Violet',
        hex: '#5F4B8B',
        note: '潘通 2018 年度色。',
      },
      {
        name: '玛萨拉酒红',
        en: 'Marsala',
        hex: '#955251',
        note: '潘通 2015 年度色。',
      },
      {
        name: '448C',
        en: 'Pantone 448 C',
        hex: '#4A412A',
        note: '被调查评为「世界最丑的颜色」，澳大利亚香烟包装强制使用。',
      },
    ],
  },
  {
    title: '学府',
    colors: [
      {
        name: '牛津蓝',
        en: 'Oxford Blue',
        hex: '#002147',
        note: '牛津大学校色。',
      },
      {
        name: '剑桥蓝',
        en: 'Cambridge Blue',
        hex: '#A3C1AD',
        note: '剑桥大学赛艇队的浅蓝。',
      },
      {
        name: '哈佛绯红',
        en: 'Harvard Crimson',
        hex: '#A51C30',
        note: '哈佛大学校色。',
      },
      {
        name: '耶鲁蓝',
        en: 'Yale Blue',
        hex: '#00356B',
        note: '耶鲁大学校色。',
      },
    ],
  },
]
