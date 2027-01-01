// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { FLOW_CHECK_MAIN, VELO8_OI } from './boards';
import type { ChartPanelState } from './model';

const OI = `oi:${VELO8_OI}:0:0`;
const VPVR = 'vpvr:800:70:20:0:0:0:0';

type ChartView = {
  label: string;
  description: string;
  confirm?: boolean;
  layout: Pick<ChartPanelState, 'studies' | 'paneWeights' | 'studyStyles' | 'hidden' | 'removed'> & Pick<Partial<ChartPanelState>, 'phoneFold'>;
};

/** Full study and pane configurations, in the order offered in the picker. */
export const CHART_VIEWS: readonly ChartView[] = [{
  label: 'Velo view',
  description: 'Volume profile, cumulative delta, open interest, funding, premium and liquidations',
  layout: {
    studies: [
      'fx-tradoor.velovolume:1:1:1:1:1:1:1:1:1:1:1:1:0:1',
      OI,
      'fx-tradoor.velofunding',
      'fx-tradoor.velopremium',
      'fx-tradoor.veloliquidations',
      VPVR,
    ].join(','),
    // Formula slots count formulas only. Place native OI between Volume and Funding.
    paneWeights: 'price:3.13,fx0:1.09,oi:1,fx1:0.63,fx2:0.47,fx3:1.16',
    studyStyles: {
      [`${OI}/up`]: '#ffffff,,',
      [`${OI}/down`]: '#d1d4dc,,',
      [`${VPVR}/value`]: '#5b9cf680,,',
      [`${VPVR}/profile`]: '#2962ff30,,',
      [`${VPVR}/va`]: ',,1',
    },
    hidden: 'ribbon,ema200,volume,liquidations',
    removed: 'ribbon,volume,liquidations',
  },
}, {
  label: 'Flow-Check',
  description: 'Market State, spot and perpetual balance, CVD Split, open interest, liquidations, Coinbase premium and WaveTrend',
  confirm: true,
  layout: {
    ...FLOW_CHECK_MAIN,
    studyStyles: {},
    hidden: 'ribbon,ema200,volume,liquidations',
    removed: 'ribbon,volume,liquidations',
  },
}];

/** Apply in one workspace edit. A chart owns its copy of the preset styles. */
export function viewPatch(view: ChartView) {
  return {
    ...view.layout,
    studyStyles: { ...view.layout.studyStyles },
    studyPanes: undefined,
    paneShut: undefined,
    paneMax: undefined,
    phoneFold: view.layout.phoneFold ?? '',
    legendShut: false,
    pctApart: false,
    footprint: false,
    heat: false,
    line: false,
    tpo: '',
  };
}
