import { ContactForm } from '@/components/contacts';
import { Card } from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import type { Contact, ContactList, Tag } from '@/types';

interface Props {
    contact: Contact;
    lists: ContactList[];
    tags: Tag[];
    attribute_names: string[];
}

export default function Edit({ contact, lists, tags, attribute_names }: Props) {
    return (
        <AppLayout title={`Edit ${contact.name}`}>
            <div className="max-w-2xl">
                <Card>
                    <ContactForm contact={contact} lists={lists} tags={tags} attributeNames={attribute_names} />
                </Card>
            </div>
        </AppLayout>
    );
}
