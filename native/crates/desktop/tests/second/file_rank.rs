//! Go to file finds a name typed with one letter too many before any long path that only holds its
//! letters in order.

use dawsha_desktop::file_rank::rank;

#[test]
fn a_name_with_one_extra_letter_is_found_first() {
    let folder = "Src/AppsPortal/Accounting/AppsPortal.Application/FixedAssets/Commands";
    let wanted = format!("{folder}/AddDevice/AddDeviceCommandHandler.cs");
    let mut files: Vec<String> = [
        "EditAssetsReturnPurchaseInvoice",
        "AddAssetsReturnPurchaseInvoice",
        "DeleteAssetsReturnPurchaseInvoice",
    ]
    .iter()
    .map(|name| format!("{folder}/AddDevice/{name}CommandHandler.cs"))
    .collect();
    files.push(wanted.clone());
    let found = rank(&files, "adddeviceocommandhandler", 10);
    assert_eq!(found.first(), Some(&wanted));
}
