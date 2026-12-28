use laravel::http::Download;
use laravel::prelude::*;

use crate::actions::reports::prices::amount;
use crate::actions::reports::{Cell, Column, Kind, Table};
use crate::http::handlers::campaign_exports::BYTE_ORDER_MARK;
use crate::http::handlers::contact_exports::inert;
use crate::http::handlers::reports::{ReportFilters, find};
use crate::models::Company;

pub async fn show(
    company: Company,
    Params((_, name, table)): Params<(String, String, String)>,
    Query(filters): Query<ReportFilters>,
) -> laravel::Result<Download> {
    let scope = filters.scope(company)?;
    let report = Box::pin(find(&name)?.build(&scope)).await?;
    let table = report
        .tables
        .into_iter()
        .find(|candidate| candidate.key == table)
        .or_abort(404)?;

    let file = if table.key == name {
        name
    } else {
        format!("{name}-{}", table.key)
    };

    Ok(Download::new(
        format!("{file}-{}-to-{}.csv", scope.period.from, scope.period.to),
        write(table, scope.company.currency.as_deref())?,
    ))
}

fn write(table: Table, currency: Option<&str>) -> laravel::Result<Vec<u8>> {
    let mut csv = csv::Writer::from_writer(BYTE_ORDER_MARK.to_vec());
    csv.write_record(table.columns.iter().map(|column| heading(column, currency)))?;

    for row in table.rows {
        csv.write_record(row.into_iter().map(|cell| inert(text(cell))))?;
    }

    Ok(csv.into_inner()?)
}

fn heading(column: &Column, currency: Option<&str>) -> String {
    match (column.kind, currency) {
        (Kind::Money, Some(currency)) => format!("{} ({currency})", column.label),
        (Kind::Country, _) => "Country code".to_owned(),
        _ => column.label.to_owned(),
    }
}

fn text(cell: Cell) -> String {
    match cell {
        Cell::Text(text) | Cell::Link { text, .. } => text,
        Cell::Number(number) => number.to_string(),
        Cell::Percent(percent) => percent.to_string(),
        Cell::Money(millionths) => amount(millionths),
        Cell::Day(day) => day.to_string(),
        Cell::Empty => String::new(),
    }
}
