// Store countries and the currency Steam prices each in: the same table as STEAM_REGIONS in crates/hex-shop/src/offers.rs (keep both in step).
export const REGION_CURRENCY = {
  RU: 'RUB', KZ: 'KZT', UA: 'UAH', US: 'USD', PL: 'PLN', GB: 'GBP', CH: 'CHF', LI: 'CHF', NO: 'NOK', AT: 'EUR', BE: 'EUR', BG: 'EUR',
  HR: 'EUR', CY: 'EUR', CZ: 'EUR', DK: 'EUR', EE: 'EUR', FI: 'EUR', FR: 'EUR', DE: 'EUR', GR: 'EUR', HU: 'EUR', IE: 'EUR', IT: 'EUR',
  LV: 'EUR', LT: 'EUR', LU: 'EUR', MT: 'EUR', NL: 'EUR', PT: 'EUR', RO: 'EUR', SK: 'EUR', SI: 'EUR', ES: 'EUR', SE: 'EUR', BR: 'BRL',
  JP: 'JPY', ID: 'IDR', MY: 'MYR', PH: 'PHP', SG: 'SGD', TH: 'THB', VN: 'VND', KR: 'KRW', MX: 'MXN', CA: 'CAD', AU: 'AUD', NZ: 'NZD',
  CN: 'CNY', IN: 'INR', CL: 'CLP', PE: 'PEN', CO: 'COP', ZA: 'ZAR', HK: 'HKD', TW: 'TWD', SA: 'SAR', AE: 'AED', IL: 'ILS', KW: 'KWD',
  QA: 'QAR', CR: 'CRC', UY: 'UYU', TR: 'USD', AR: 'USD', BY: 'USD', UZ: 'USD', AM: 'USD', AZ: 'USD', GE: 'USD', KG: 'USD', MD: 'USD',
  TJ: 'USD', TM: 'USD', EG: 'USD', MA: 'USD', DZ: 'USD', TN: 'USD', JO: 'USD', LB: 'USD', IQ: 'USD', OM: 'USD', BH: 'USD', PK: 'USD',
  BD: 'USD', NP: 'USD', LK: 'USD', BO: 'USD', EC: 'USD', PY: 'USD', GT: 'USD', HN: 'USD', NI: 'USD', PA: 'USD', SV: 'USD', DO: 'USD',
  VE: 'USD'
};

/** The currency prices are shown in: the one picked in Settings, else Steam's own for the store country. */
export const shownCurrency = (s) => (s && s.currency) || (s && REGION_CURRENCY[s.region]) || '';
