// SPDX-License-Identifier: AGPL-3.0-or-later
import { expect, it } from 'vitest';

import { carryOn } from './series.ts';

const after = (...cells: string[]) => carryOn(cells, 3, 'en-GB')?.join(' | ') ?? null;

it('goes on with the days of the week and the months', () => {
  expect(after('Monday')).toBe('Tuesday | Wednesday | Thursday');
  expect(after('Sat')).toBe('Sun | Mon | Tue');
  expect(after('SUNDAY')).toBe('MONDAY | TUESDAY | WEDNESDAY');
  expect(after('Monday evening')).toBe('Tuesday evening | Wednesday evening | Thursday evening');
  expect(after('Monday', 'Wednesday')).toBe('Friday | Sunday | Tuesday');
  expect(after('November')).toBe('December | January | February');
  expect(after('November 2027')).toBe('December 2027 | January 2028 | February 2028');
  // May is long and short. What is before it tells.
  expect(after('May')).toBe('June | July | August');
  expect(after('Apr', 'May')).toBe('Jun | Jul | Aug');
  expect(carryOn(['lundi'], 2, 'fr')).toEqual(['mardi', 'mercredi']);
  expect(carryOn(['4 stycznia 2027'], 1, 'pl')).toEqual(['5 stycznia 2027']);
});

it('goes on with dates, over the ends of months and years', () => {
  expect(after('30 December 2027')).toBe('31 December 2027 | 1 January 2028 | 2 January 2028');
  expect(after('Monday 4 January 2027', 'Monday 11 January 2027')).toBe('Monday 18 January 2027 | Monday 25 January 2027 | Monday 1 February 2027');
  expect(after('Friday 1st January')).toBe('Saturday 2nd January | Sunday 3rd January | Monday 4th January');
  expect(after('January 30, 2027')).toBe('January 31, 2027 | February 1, 2027 | February 2, 2027');
  expect(after('31 January 2027', '31 March 2027')).toBe('31 May 2027 | 31 July 2027 | 30 September 2027');
  expect(after('1 May 2027, 19:30')).toBe('2 May 2027, 19:30 | 3 May 2027, 19:30 | 4 May 2027, 19:30');
  expect(after('30/01/2027')).toBe('31/01/2027 | 01/02/2027 | 02/02/2027');
  expect(after('4/1/27', '11/1/27')).toBe('18/1/27 | 25/1/27 | 1/2/27');
  expect(after('2027-02-27')).toBe('2027-02-28 | 2027-03-01 | 2027-03-02');
  expect(carryOn(['1/4/2027'], 1, 'en-US')).toEqual(['1/5/2027']);
  expect(carryOn(['31.12.2027'], 1, 'de')).toEqual(['01.01.2028']);
});

it('goes on with times, by the hour or as long as each lasts', () => {
  expect(after('09:00')).toBe('10:00 | 11:00 | 12:00');
  expect(after('9:00', '9:30')).toBe('10:00 | 10:30 | 11:00');
  expect(after('22:30')).toBe('23:30 | 00:30 | 01:30');
  expect(after('10 am')).toBe('11 am | 12 pm | 1 pm');
  expect(after('9am', '9.30am')).toBe('10.00am | 10.30am | 11.00am');
  expect(after('09:00–09:45')).toBe('09:45–10:30 | 10:30–11:15 | 11:15–12:00');
  expect(after('Monday 09:00', 'Monday 10:00')).toBe('Monday 11:00 | Monday 12:00 | Monday 13:00');
});

it('goes on with numbers, whatever is round them', () => {
  expect(after('1')).toBe('2 | 3 | 4');
  expect(after('Week 9')).toBe('Week 10 | Week 11 | Week 12');
  expect(after('A08')).toBe('A09 | A10 | A11');
  expect(after('1st')).toBe('2nd | 3rd | 4th');
  expect(after('10th', '11th')).toBe('12th | 13th | 14th');
  expect(after('5', '10')).toBe('15 | 20 | 25');
  expect(after('£2.50', '£3.00')).toBe('£3.50 | £4.00 | £4.50');
  expect(after('0', '0.5')).toBe('1.0 | 1.5 | 2.0');
  expect(after('9,000', '10,000')).toBe('11,000 | 12,000 | 13,000');
  expect(carryOn(['0,5', '1'], 3, 'de')).toEqual(['1,5', '2', '2,5']);
  expect(carryOn(['9.000', '10.000'], 1, 'de')).toEqual(['11.000']);
  expect(after('2098/99', '2099/00')).toBe('2100/01 | 2101/02 | 2102/03');
  expect(after('2026/27')).toBe('2027/28 | 2028/29 | 2029/30');
  expect(after('1–10', '11–20')).toBe('21–30 | 31–40 | 41–50');
  // There is nothing under none.
  expect(after('3', '2')).toBe('1 | 0');
});

it('lets those that come round again take turns', () => {
  expect(after('Ada', 'Grace', 'Alan', 'Ada')).toBe('Grace | Alan | Ada');
  expect(after('Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Mon')).toBe('Tue | Wed | Thu');
  expect(after('Closed', 'Closed')).toBe('Closed | Closed | Closed');
});

it('says nothing where nobody can tell', () => {
  expect(after('Ada')).toBeNull();
  expect(after('Ada', 'Grace')).toBeNull();
  expect(after('9–10am')).toBeNull();
  expect(after('Room 2, bed 4')).toBeNull();
  // What is above may be the heading of it.
  expect(after('Day', 'Monday')).toBe('Tuesday | Wednesday | Thursday');
});
