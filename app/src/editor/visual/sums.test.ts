// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, it } from 'vitest';

import { productsOf, sumOf } from './sums.ts';

const sum = (cells: string[], language = 'en-GB') => {
  const made = sumOf(cells, language);
  return 'refused' in made ? made.refused : made.text;
};

it('writes the sum the way the numbers are written', () => {
  expect(sum(['Amount', '£1,350.00', '£900.50', ''])).toBe('£2,250.50');
  expect(sum(['0.1', '0.2'])).toBe('0.3');
  expect(sum(['450', '900'])).toBe('1,350');
  expect(sum(['1450', '900'])).toBe('2350');
  expect(sum(['£450', '900'])).toBe('£1,350');
  expect(sum(['25%', '12.5%'])).toBe('37.5%');
  expect(sum(['GBP 20', 'GBP 30'])).toBe('GBP 50');
  expect(sum(['1 day', '3 days'])).toBe('4');
  expect(sum(['2 days', '3 days'])).toBe('5 days');
  expect(sum(['US$5', 'US$6.25'])).toBe('US$11.25');
});

it('knows the signs other languages have', () => {
  expect(sum(['1.350,00 €', '900,50 €'])).toBe('2.250,50 €');
  expect(sum(['1,350'], 'en-GB')).toBe('1,350');
  expect(sum(['1,5', '2'], 'en-GB')).toBe('3,5');
  expect(sum(['1.350', '650'], 'de')).toBe('2.000');
  expect(sum(["1'350.50", '10'], 'de-CH')).toBe("1'360.50");
  expect(sum(['1 350', '650'], 'fr')).toBe('2 000');
});

it('goes below zero', () => {
  expect(sum(['100', '-250.5'])).toBe('-150.5');
  expect(sum(['£100', '−£20', '–'])).toBe('£80');
  expect(sum(['(300)', '100'])).toBe('(200)');
});

it('says what it could not add', () => {
  expect(sumOf(['Amount', '10', 'to follow', '-', '20'], 'en')).toEqual({ text: '30', count: 2, left: ['to follow'] });
  expect(sum(['£10', '€20'])).toBe('These numbers are not all of one kind: some have £ and some €. They have no sum.');
  expect(sum(['5%', '20 kg'])).toContain('have no sum');
  expect(sum(['Boat', 'Trips'])).toContain('no numbers');
  // A date, a time and a number that is not whole are none.
  expect(sum(['14.03.2026', '10:30', '1,35,'])).toContain('no numbers');
});

it('finds the average (#466)', () => {
  const average = (cells: string[]) => {
    const made = sumOf(cells, 'en-GB', true);
    return 'refused' in made ? made.refused : made.text;
  };
  expect(average(['Marks', '4', '5', '4'])).toBe('4.3');
  expect(average(['450', '900'])).toBe('675');
  expect(average(['£10', '£15'])).toBe('£12.50');
  expect(average(['£10', '£10', '£10.01'])).toBe('£10.00');
  expect(average(['-1', '-2'])).toBe('-1.5');
  expect(average(['£10', '€20'])).toContain('have no average');
});

it('multiplies each row (#466)', () => {
  const times = (a: string, b: string, language = 'en-GB') => productsOf([[a, b]], language)[0];
  expect(times('3', '£12.50')).toBe('£37.50');
  expect(times('£1,250.00', '12')).toBe('£15,000.00');
  expect(times('2', '£12')).toBe('£24');
  expect(times('1.2', '£12')).toBe('£14.40');
  expect(times('0.333', '£10.00')).toBe('£3.33');
  expect(times('20%', '£450')).toBe('£90');
  expect(times('17.5%', '£99.99')).toBe('£17.50');
  expect(times('3 hours', '€20')).toBe('€60');
  expect(times('2,5', '10,00 €', 'de')).toBe('25,00 €');
  expect(times('2.5', '1.5')).toBe('3.75');
  expect(times('2.5', '4')).toBe('10');
  expect(times('-2', '£5')).toBe('-£10');
  expect(times('Total', '£5')).toBeNull();
  expect(times('', '£5')).toBeNull();
  expect(times('£2', '£5')).toBeNull();
  // One row can say what the signs of all of them are.
  expect(productsOf([['2', '1.350,00 €'], ['3', '1.500 €']], 'en-GB')).toEqual(['2.700,00 €', '4.500 €']);
});
